import { describe, expect, it, vi } from 'vitest'
import { asmTargetOfKey, LAMBDA_KEY, type LegKey, legOfKey } from '../../src/flag-keys'
import type { History } from '../../src/history'
import { HISTORY_BYTES, legBudget, type RunReply } from '../../src/protocol'
import { rewindLeg, startRun } from '../../src/sessions'
import { SETTLE_MS } from '../../src/view-legs'
import { noSessionReply } from './session-fixtures'
import {
  ARM64,
  CLIF,
  CLIF_2,
  CLIF_SPEED,
  fakeTimers,
  LLVM,
  LLVM_1,
  LLVM_2,
  type Page,
  page,
  RXM,
  RXM_1,
  RXM_2,
  TM_BINARY,
  TM_SYMBOLIC,
  TM_UNARY,
  X86,
  X86_2,
} from './view-legs-fixture'

fakeTimers()

describe('when a view goes to its new run', () => {
  it('moves a view when its new run is recorded whole', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()

    p.choose('a', RXM_2)
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
    expect(p.keyOfView('a'), 'as it is asked for').toBe(RXM)
    p.legReady(RXM_2)
    expect(p.keyOfView('a'), 'at its first step').toBe(RXM)
    p.frames(RXM_2, null)
    expect(p.keyOfView('a'), 'part recorded').toBe(RXM)
    expect(p.moves()).toBe(0)

    p.frames(RXM_2, 'ended', 2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.moves()).toBe(1)
    expect(p.posts(), 'the run it left').toEqual([`drop ${RXM}`])
    expect([...p.session.legs.keys()]).toEqual([RXM_2])
  })

  it('moves it SETTLE_MS after leg-ready when the run is still recording', () => {
    const p = page([['a', 'tm', TM_UNARY]])
    p.run()
    p.choose('a', TM_SYMBOLIC)

    p.legReady(TM_SYMBOLIC)
    vi.advanceTimersByTime(100)
    p.frames(TM_SYMBOLIC, null)
    vi.advanceTimersByTime(149)
    expect(p.keyOfView('a'), 'at 249 ms').toBe(TM_UNARY)
    vi.advanceTimersByTime(1)
    expect(p.keyOfView('a'), 'at 250 ms').toBe(TM_SYMBOLIC)
    expect(p.moves()).toBe(1)
    expect(p.posts()).toEqual([`ensure ${TM_SYMBOLIC} at 0`, `drop ${TM_UNARY}`])
  })

  it.each<[kind: 'clif' | 'llvm', from: LegKey, to: LegKey]>([
    ['clif', CLIF, CLIF_SPEED],
    ['llvm', LLVM, LLVM_2],
  ])('moves a view of %s SETTLE_MS after the first frames, which follow its listing', (kind, from, to) => {
    const p = page([['a', kind, from]])
    p.run()
    p.choose('a', to)

    p.listing(to)
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.keyOfView('a'), 'with a listing and no step').toBe(from)
    p.frames(to, null)
    vi.advanceTimersByTime(SETTLE_MS - 1)
    expect(p.keyOfView('a')).toBe(from)
    vi.advanceTimersByTime(1)
    expect(p.keyOfView('a')).toBe(to)
  })

  /** The wait keeps the buttons of a view at rest from going off and on, which is no use to any other. */
  it.each<[what: string, from: LegKey, to: LegKey, before: (p: Page) => void, after: (p: Page) => void]>([
    ['that plays', CLIF, CLIF_SPEED, (p) => p.recording(CLIF), (p) => p.press('a', '⏵')],
    ['with a ⏭ pressed since', CLIF, CLIF_SPEED, (p) => p.recording(CLIF), (p) => p.press('a', '⏭')],
    ['on an arm64 listing', ARM64, X86, (p) => p.whole(ARM64), () => undefined],
    ['on a run that was refused', CLIF, CLIF_SPEED, (p) => p.listing(CLIF, 'no listing'), () => undefined],
  ])('moves a view %s at the first frames of its new run', (_, from, to, before, after) => {
    const p = page([['a', legOfKey(from), from]])
    p.start()
    before(p)
    p.choose('a', to)
    after(p)
    p.listing(to)
    expect(p.keyOfView('a'), 'at its listing').toBe(from)
    p.frames(to, null)
    expect(p.keyOfView('a')).toBe(to)
  })

  it.each([
    ['', () => undefined],
    [', a compile awaited', (p: Page) => p.edit()],
  ])(
    'stops the play of a run left for an arm64 listing at the choice%s, where no other view stays on it',
    (_, first) => {
      const playing = (...stay: string[]): Page => {
        const p = page(['a', ...stay].map((id) => [id, 'asm', X86] as const))
        p.start()
        p.recording(X86)
        p.press('a', '▶')
        p.press('a', '⏵')
        first(p)
        p.choose('a', ARM64)
        return p
      }
      const at = (p: Page) => [p.keyOfView('a'), p.session.leg(X86).playing, p.session.leg(X86).hist.currentStep]
      const p = playing()
      expect(at(p)).toEqual([X86, false, 1])
      p.choose('a', X86)
      expect(at(p), 'and back before the listing came').toEqual([X86, false, 1])
      expect(at(playing('b')), 'with a view that stays').toEqual([X86, true, 1])
    },
  )

  /** Two views leave `X86`, and `b` presses `⏭` before the run it is to go to has frames. */
  const waitingToRun = (): Page => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'asm', X86],
    ])
    p.start()
    p.recording(X86)
    p.set('a', X86_2)
    p.choose('b', X86_2)
    p.press('b', '⏭')
    expect(p.toEndOn('b'), 'precondition: ⏭ waits').toBe(true)
    p.posts()
    return p
  }

  it('drops a ⏭ that waits at the choice of an arm64 listing, and does not run it on the way back', () => {
    const p = waitingToRun()
    p.set('a', ARM64)
    p.choose('b', ARM64)
    expect(p.toEndOn('b'), 'at the choice').toBe(false)
    p.set('a', X86)
    p.choose('b', X86)
    expect([p.keyOfView('b'), p.toEndOn('b')], 'back before the listing came').toEqual([X86, false])
    expect(p.posts().filter((post) => post.startsWith('run'))).toEqual([])
  })

  it('keeps a ⏭ that waits in any other view, where one leaves its run for an arm64 listing', () => {
    const p = waitingToRun()
    p.set('b', X86)
    p.choose('a', ARM64)
    expect(p.toEndOn('b')).toBe(true)
    expect(p.posts(), 'of the run it stays on').toContain(`run ${X86} to its end`)

    const r = waitingToRun()
    r.choose('a', ARM64)
    expect(r.toEndOn('b'), 'of the run it still waits for').toBe(true)

    const q = waitingToRun()
    q.set('a', X86)
    q.choose('b', ARM64)
    expect(q.toEndOn('a'), 'and drops one that waits in the view which leaves').toBe(false)
  })

  /** Which of two views of a run goes to the arm64 listing: the first of its kind on the page, or the second. */
  const orders = [
    ['a', 'b'],
    ['b', 'a'],
  ] as const
  /** A button on in the other view, from before it chooses another run or pressed as it waits for that. */
  const presses = [
    { on: 'the ⏵ under way', early: '⏵', plays: true },
    { on: 'a ⏵ pressed as it waits', late: '⏵', plays: true },
    { on: 'a ⏭ pressed as it waits', late: '⏭', plays: false },
  ] as const
  type Press = { readonly on: string; readonly plays: boolean } & { readonly [when in 'early' | 'late']?: '⏵' | '⏭' }
  it.each(
    orders.flatMap(([goes, other]) =>
      presses.flatMap((press: Press) => [true, false].map((first) => ({ goes, other, first, ...press }))),
    ),
  )(
    'an arm64 choice in $goes leaves $on in $other, which leaves the run too (arm64 chosen first: $first)',
    ({ goes, other, first, early, late, plays }) => {
      const p = page(['a', 'b'].map((id) => [id, 'asm', X86] as const))
      p.start()
      p.recording(X86)
      if (early !== undefined) p.press(other, early)
      if (first) p.choose(goes, ARM64)
      p.choose(other, X86_2)
      if (late !== undefined) p.press(other, late)
      if (!first) p.choose(goes, ARM64)
      p.whole(ARM64)
      expect([p.keyOfView(goes), p.keyOfView(other)], 'the listing first').toEqual([ARM64, X86])
      p.recording(X86_2)
      expect(p.keyOfView(other)).toBe(X86_2)
      const { playing, running } = p.session.leg(X86_2)
      expect([playing, running]).toEqual([plays, !plays])
    },
  )

  /** Till its listing comes, that view has no button to stop the play with. */
  it.each(orders)('a play goes on in no view left waiting for an arm64 listing alone (%s)', (goes, other) => {
    const p = page(['a', 'b'].map((id) => [id, 'asm', X86] as const))
    p.start()
    p.recording(X86)
    p.press(other, '⏵')
    p.choose(goes, ARM64)
    p.choose(other, X86_2)
    p.recording(X86_2)
    expect([p.keyOfView(goes), p.keyOfView(other)], 'the run first').toEqual([X86, X86_2])
    expect([X86, X86_2].map((key) => p.session.leg(key).playing)).toEqual([false, true])
  })

  it.each(orders)('a play goes back to the run of a view left waiting for an arm64 listing (%s)', (goes, other) => {
    const p = page(['a', 'b'].map((id) => [id, 'asm', X86] as const))
    p.start()
    p.recording(X86)
    p.press(other, '⏵')
    p.choose(goes, ARM64)
    p.choose(other, X86_2)
    p.recording(X86_2)
    p.choose(other, X86)
    expect([p.keyOfView(goes), p.keyOfView(other)], 'the run both show').toEqual([X86, X86])
    expect(p.session.leg(X86).playing).toBe(true)
  })

  it.each([
    ['⏵', CLIF_SPEED, 1],
    ['⏭', CLIF, 2],
  ] as const)(
    '%s pressed in one of two views of a run takes each view it is on in there at the first frames',
    (button, other, moves) => {
      const p = page([
        ['a', 'clif', CLIF],
        ['b', 'clif', CLIF],
      ])
      p.start()
      p.recording(CLIF)
      p.set('a', CLIF_SPEED)
      p.choose('b', CLIF_SPEED)
      p.press('a', button)
      expect([p.toEndOn('a'), p.toEndOn('b')], 'precondition: a ⏭ is on where it was pressed').toEqual([
        button === '⏭',
        false,
      ])
      p.recording(CLIF_SPEED)
      expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([CLIF_SPEED, other])
      vi.advanceTimersByTime(SETTLE_MS)
      expect([p.keyOfView('b'), p.moves()]).toEqual([CLIF_SPEED, moves])
    },
  )

  it('moves at once to a leg that cannot run', () => {
    const p = page([
      ['a', 'tm', TM_UNARY],
      ['b', 'clif', CLIF],
    ])
    p.run()

    p.choose('a', TM_BINARY)
    p.legReady(TM_BINARY, 'too wide')
    expect(p.keyOfView('a'), 'a TM the encoding declines').toBe(TM_BINARY)
    p.choose('b', CLIF_SPEED)
    p.listing(CLIF_SPEED, 'no listing')
    expect(p.keyOfView('b'), 'a listing refused').toBe(CLIF_SPEED)
    expect(p.moves()).toBe(2)
  })

  it('an arm64 view moves at its listing', () => {
    const p = page([['a', 'asm', X86]])
    p.run()
    p.choose('a', ARM64)
    expect(p.keyOfView('a')).toBe(X86)
    p.listing(ARM64)
    expect(p.keyOfView('a')).toBe(ARM64)
  })

  it('moves a view to a target whose package did not load, which is to say so', () => {
    const p = page([['a', 'asm', X86]])
    p.run()
    p.choose('a', ARM64)
    p.deliver({ kind: 'asm-load', target: 'arm64', state: 'loading' })
    expect(p.keyOfView('a')).toBe(X86)
    p.deliver({ kind: 'asm-load', target: 'arm64', state: 'failed' })
    expect(p.keyOfView('a')).toBe(ARM64)
  })

  it('moves no view for a failed load of another target', () => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'asm', ARM64],
    ])
    p.run()
    p.choose('a', X86_2)
    p.deliver({ kind: 'asm-load', target: 'arm64', state: 'failed' })
    expect(p.keyOfView('a')).toBe(X86)
  })

  it.each([
    ['clif', CLIF, CLIF_SPEED, 'llvm'],
    ['llvm', LLVM, LLVM_2, 'clif'],
  ] as const)('moves a %s view to a run whose package did not load, which is to say so', (kind, was, next, other) => {
    const p = page([['a', kind, was]])
    p.start({ [was]: 'does not lower' })
    p.choose('a', next)
    p.deliver({ kind: `${kind}-load`, state: 'loading' })
    expect(p.keyOfView('a'), 'its reason stays till then').toBe(was)
    p.deliver({ kind: `${other}-load`, state: 'failed' })
    expect(p.keyOfView('a'), "another package's failure is not its own").toBe(was)
    p.deliver({ kind: `${kind}-load`, state: 'failed' })
    expect(p.keyOfView('a')).toBe(next)
  })

  it('moves at once, asking for nothing, to a whole run another view shows', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM_2],
    ])
    p.run()
    p.choose('a', RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.posts()).toEqual([`drop ${RXM}`])
  })

  it('moves a view that has shown nothing yet as it asks for its new run', () => {
    const p = page([['a', 'clif', CLIF]])
    p.edit()
    p.post()
    p.compiled()

    p.choose('a', CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    expect(p.posts(), 'so no listing of the first line can flash up').toEqual([
      `ensure ${CLIF_SPEED} at 0`,
      `drop ${CLIF}`,
    ])
  })

  it('leaves a view sharing the old run where it is', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.start()
    p.frames(RXM, null, [1, 2, 3])
    p.press('b', '▶')
    p.press('b', '⏵')
    const old = p.session.leg<'rxm'>(RXM)
    expect(old.hist.currentStep, 'precondition: off step 0').toBe(1)

    p.choose('a', RXM_2)
    p.legReady(RXM_2)
    p.frames(RXM_2, 'ended')
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.keyOfView('b')).toBe(RXM)
    expect(p.session.legs.get(RXM)).toBe(old)
    expect([old.hist.currentStep, old.playing]).toEqual([1, true])
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
    p.tick()
    p.tick()
    expect(old.hist.currentStep, 'and the player steps it').toBe(2)
  })
})

describe('⏵ and ⏭ at a move', () => {
  it.each([
    ['rxm', RXM, RXM_2],
    ['tm', TM_SYMBOLIC, TM_BINARY],
    ['clif', CLIF, CLIF_SPEED],
  ] as const)('a view that is playing plays on in its new run: %s', (kind, was, next) => {
    const p = page([['a', kind, was]])
    p.run()
    p.choose('a', next)
    p.press('a', '⏵')
    p.recording(next)
    p.frames(next, 'ended', 3)
    expect(p.keyOfView('a')).toBe(next)
    const leg = p.session.leg(next)
    expect([leg.playing, leg.hist.currentStep]).toEqual([true, 0])
    p.tick()
    p.tick()
    expect(leg.hist.currentStep, 'and the player steps it').toBe(1)
  })

  it('a play that ended while its view waited does not start again', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_2)
    p.press('a', '⏵')
    for (let i = 0; i < 3; i++) p.tick()
    expect(p.session.leg(RXM).playing, 'precondition: at the end of the old run').toBe(false)
    p.legReady(RXM_2)
    p.frames(RXM_2, 'ended')
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.session.leg(RXM_2).playing).toBe(false)
  })

  it('a play of the old program, held across an edit, does not start the new one', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.edit()
    p.post()
    p.compiled()
    p.press('a', '⏵')
    p.whole(CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    expect(p.session.leg(CLIF_SPEED).playing).toBe(false)
  })

  it('a view that is playing does not play a new run whose stepper has thrown', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.press('a', '⏵')
    p.recording(CLIF_SPEED)
    p.listing(CLIF_SPEED, 'the stepper threw')
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    expect(p.session.leg(CLIF_SPEED).playing).toBe(false)
  })

  it('a play that a throw ended does not go on in the run chosen next', () => {
    const p = page([['a', 'clif', CLIF]])
    p.start()
    p.recording(CLIF)
    p.press('a', '⏵')
    p.listing(CLIF, 'the stepper threw')
    p.choose('a', CLIF_SPEED)
    p.whole(CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    expect(p.session.leg(CLIF_SPEED).playing).toBe(false)
  })

  it.each(['still recording', 'recorded whole'] as const)(
    'a ⏭ under way ends at the choice, and a new run %s is shown at its first step',
    (state) => {
      const p = page([['a', 'rxm', RXM]])
      p.start()
      p.press('a', '⏭')
      p.choose('a', RXM_2)
      expect(p.posts()).toEqual([`run ${RXM} to its end`, `stop ${RXM}`, `ensure ${RXM_2} at 0`])
      expect(p.toEndOn('a'), 'at the choice').toBe(false)
      const old = p.session.leg(RXM)
      p.frames(RXM, null, 3)
      expect(old.hist.currentStep, 'the head of the run on screen stays').toBe(0)
      p.recording(RXM_2)
      if (state === 'recorded whole') p.frames(RXM_2, 'ended', 3)
      else vi.advanceTimersByTime(SETTLE_MS)
      expect(p.keyOfView('a')).toBe(RXM_2)
      expect(p.posts()).toEqual([`drop ${RXM}`])
      expect([p.toEndOn('a'), p.session.leg(RXM_2).hist.currentStep]).toEqual([false, 0])
    },
  )

  it("a link's run to its step ends at the choice, and the step line goes on saying that step", () => {
    const p = page([['a', 'rxm', RXM]])
    p.start()
    p.recording(RXM)
    const old = p.session.leg(RXM)
    old.pending = 5
    startRun(old, RXM, p.client, 5, () => undefined)
    p.posts()
    const said = p.stepText('a')
    expect(said, 'precondition').toContain('going to step 5 from the link')
    p.choose('a', RXM_2)
    expect(p.posts()).toEqual([`stop ${RXM}`, `ensure ${RXM_2} at 0`])
    expect(p.stepText('a')).toBe(said)
    p.settle(RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.posts()).toEqual([`drop ${RXM}`])
  })

  it('⏵ goes on in the old run too where another view still shows it', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.start()
    p.frames(RXM, null, [1, 2, 3])
    p.press('a', '⏵')
    p.choose('a', RXM_2)
    p.settle(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM])
    const legs = [RXM, RXM_2].map((key) => p.session.leg(key))
    expect(legs.map((leg) => leg.playing)).toEqual([true, true])
    p.tick()
    p.tick()
    expect(
      legs.map((leg) => leg.hist.currentStep),
      'and the player steps both',
    ).toEqual([1, 1])
  })

  it('a ⏭ under way goes on where another view stays on the run, and not in the run chosen', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.start()
    p.press('a', '⏭')
    p.posts()
    p.choose('a', RXM_2)
    p.settle(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM])
    expect([p.toEndOn('a'), p.toEndOn('b')]).toEqual([false, true])
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
    p.choose('b', RXM_2)
    expect(p.posts(), 'and ends once that one leaves too').toEqual([`stop ${RXM}`, `drop ${RXM}`])
    expect(p.toEndOn('b')).toBe(false)
  })

  it.each(['⏵', '⏭'] as const)('%s does not start a run another view already shows', (button) => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM_2],
    ])
    p.start()
    p.frames(RXM_2, null)
    vi.advanceTimersByTime(SETTLE_MS)
    p.press('a', button)
    p.posts()
    p.choose('a', RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    const { playing, running, hist } = p.session.leg(RXM_2)
    expect([playing, running, hist.currentStep]).toEqual([false, false, 0])
    expect(p.posts().filter((post) => !post.startsWith('stop'))).toEqual([`drop ${RXM}`])
  })

  it('two views that move together play on', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.run()
    p.press('a', '⏵')
    p.set('a', RXM_2)
    p.choose('b', RXM_2)
    p.settle(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM_2])
    expect(p.session.leg(RXM_2).playing).toBe(true)
  })

  it('a playing view leaves a run already playing with no view on it as it is', () => {
    const p = page(
      [
        ['a', 'rxm', RXM],
        ['b', 'rxm', RXM_2],
      ],
      [RXM],
    )
    p.run()
    p.press('a', '⏵')
    p.press('b', '⏵')
    p.close('a')
    p.choose('b', RXM)
    expect(p.keyOfView('b')).toBe(RXM)
    expect(p.session.leg(RXM).playing).toBe(true)
  })

  it('a view paused in its new run is paused when its flags are changed back', () => {
    const p = page([['a', 'rxm', RXM]], [RXM])
    p.start()
    p.recording(RXM)
    p.press('a', '⏵')
    p.choose('a', RXM_2)
    p.settle(RXM_2)
    expect(p.session.leg(RXM_2).playing, 'precondition: it plays on').toBe(true)
    p.press('a', '⏵')
    for (let i = 0; i < 3; i++) p.tick()
    p.choose('a', RXM)
    expect(p.keyOfView('a')).toBe(RXM)
    const { playing, hist } = p.session.leg(RXM)
    expect([playing, hist.currentStep]).toEqual([false, 0])
  })

  it('a ⏭ under way ends in a run the results line keeps too', () => {
    const p = page([['a', 'rxm', RXM]], [RXM])
    p.start()
    p.press('a', '⏭')
    p.choose('a', RXM_2)
    p.settle(RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect(p.posts()).toEqual([`run ${RXM} to its end`, `stop ${RXM}`, `ensure ${RXM_2} at 0`])
    const old = p.session.leg(RXM)
    p.frames(RXM, null, 3)
    expect([old.running, old.hist.currentStep], 'and its head stays').toEqual([false, 0])
  })
})

/** Steps 3 to 6 of every run are a setup, which `a`'s view goes over and `b`'s, where there is one, steps through. */
describe('views that stop on different frames', () => {
  const over = (frame: { readonly step: number }): boolean => frame.step < 3 || frame.step > 6
  const both = (): Page => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.slotOf('a').setStops(over)
    p.start()
    p.frames(RXM, null, [1, 2, 3, 4, 5, 6, 7])
    return p
  }

  /** The view that started `key`'s play, found by identity: `toEqual` takes two slots on one key for the same. */
  const starterOf = (p: Page, key: LegKey): string | undefined =>
    ['a', 'b'].find((id) => p.slotOf(id) === p.session.leg(key).playedBy)

  it.each([
    ['a', 7],
    ['b', 3],
  ] as const)('a play goes on in the new run by the setting of %s, which started it', (by, to) => {
    const p = both()
    p.press(by, '⏵')
    p.set('a', RXM_2)
    p.choose('b', RXM_2)
    p.legReady(RXM_2)
    p.frames(RXM_2, 'ended', [1, 2, 3, 4, 5, 6, 7])
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM_2])
    const leg = p.session.leg(RXM_2)
    expect([leg.playing, starterOf(p, RXM_2)]).toEqual([true, by])
    leg.hist.seek(2)
    for (let i = 0; i < 2; i += 1) p.tick()
    expect(leg.hist.currentStep).toBe(to)
  })

  it('a play taken along by another view than the one that started it goes on by that view’s', () => {
    const p = both()
    p.press('a', '⏵')
    p.choose('b', RXM_2)
    p.settle(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM, RXM_2])
    expect([RXM, RXM_2].map((key) => starterOf(p, key))).toEqual(['a', 'b'])
  })

  it('a ⏵ pressed while its view waits is that view’s in the new run', () => {
    const p = both()
    p.press('a', '⏵')
    p.press('a', '⏵')
    p.set('a', RXM_2)
    p.choose('b', RXM_2)
    p.press('b', '⏵')
    p.settle(RXM_2)
    expect([p.session.leg(RXM_2).playing, starterOf(p, RXM_2)]).toEqual([true, 'b'])
  })

  it('a ⏭ under way that a choice ends inside a setup goes on to the setup’s end', () => {
    const p = page([['a', 'rxm', RXM]])
    p.slotOf('a').setStops(over)
    p.start()
    p.press('a', '⏭')
    p.frames(RXM, null, [1, 2, 3, 4])
    const { hist } = p.session.leg(RXM)
    expect(hist.currentStep, 'precondition: inside').toBe(4)
    p.choose('a', RXM_2)
    p.frames(RXM, null, [5, 6, 7, 8])
    expect(hist.currentStep).toBe(7)
  })

  it.each(['a', 'b'] as const)('so does one that two views leave together, where %s goes over setups', (id) => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.slotOf(id).setStops(over)
    p.start()
    p.press(id, '⏭')
    p.frames(RXM, null, [1, 2, 3, 4])
    p.set('a', RXM_2)
    p.choose('b', RXM_2)
    const stops = p.posts().filter((post) => post.startsWith('stop'))
    expect(stops, 'one for the run').toEqual([`stop ${RXM}`])
    p.frames(RXM, null, [5, 6, 7, 8])
    expect(p.session.leg(RXM).hist.currentStep).toBe(7)
  })

  it('a ⏭ that goes on in a run stopped at a cap inside a setup goes to the last stop', () => {
    const p = page([['a', 'clif', CLIF]])
    p.slotOf('a').setStops(over)
    p.run()
    p.choose('a', CLIF_SPEED)
    p.press('a', '⏭')
    p.listing(CLIF_SPEED)
    p.frames(CLIF_SPEED, 'capped', [0, 1, 2, 3, 4])
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    expect(p.session.leg(CLIF_SPEED).hist.currentStep).toBe(2)
  })
})

describe('a step control pressed while a view waits', () => {
  /** A view at rest on step 1 of its old run, whose new one has `steps`. */
  const waitingFor = (...steps: number[]): Page => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.start()
    p.recording(CLIF)
    p.press('a', '▶')
    p.set('b', CLIF_SPEED)
    p.choose('a', CLIF_SPEED)
    p.listing(CLIF_SPEED)
    if (steps.length > 0) p.frames(CLIF_SPEED, null, steps)
    expect([shown(p), p.keyOfView('b')], 'precondition').toEqual([[CLIF, 1, false, false], CLIF])
    p.posts()
    return p
  }
  /** The run `a` shows, its step, and whether `⏵` and `⏭` are on in it. */
  const shown = (p: Page) => {
    const { hist, playing, running } = p.session.leg(p.keyOfView('a') as LegKey)
    return [p.keyOfView('a'), hist.currentStep, playing, running]
  }

  it.each([
    ['▶', 1, false, false],
    ['◀', 0, false, false],
    ['↺', 0, false, false],
    ['⏵', 0, true, false],
    ['⏭', 2, false, true],
  ] as const)('%s acts on the new run once that has its first frames', (button, step, playing, running) => {
    const p = waitingFor(0, 1, 2)
    p.press('a', button)
    expect(shown(p)).toEqual([CLIF_SPEED, step, playing, running])
    expect(p.keyOfView('b'), 'the other view that waits for it').toBe(CLIF)
    expect(p.posts()).toEqual(running ? [`run ${CLIF_SPEED} to its end`] : [])
    p.press('a', button)
    expect(shown(p).slice(2), 'and pressed again').toEqual([false, false])
    p.posts()
    vi.advanceTimersByTime(SETTLE_MS)
    expect([p.keyOfView('b'), p.moves()], 'once its own wait is over').toEqual([CLIF_SPEED, 2])
    expect(p.posts()).toEqual([`drop ${CLIF}`])
  })

  it('ends the wait for the run once no other view waits for it', () => {
    const p = waitingFor(0, 1, 2)
    p.close('b')
    p.press('a', '▶')
    expect(p.keyOfView('a'), 'precondition').toBe(CLIF_SPEED)
    expect(vi.getTimerCount()).toBe(0)
  })

  it.each([
    ['⏵', '⏵'],
    ['⏵', '⏭'],
    ['⏭', '⏵'],
    ['⏭', '⏭'],
  ] as const)('with %s on in the new run through another view, %s goes on in it', (on, button) => {
    const p = waitingFor(0, 1, 2)
    p.press('b', on)
    expect(shown(p), 'precondition: it waits still').toEqual([CLIF, 1, false, false])
    p.posts()
    p.press('a', button)
    expect(shown(p)).toEqual([CLIF_SPEED, on === '⏵' ? 0 : 2, on === '⏵', on === '⏭'])
    expect(p.posts()).toEqual([`drop ${CLIF}`])
    p.press('a', button)
    const { playing, running } = p.session.leg(CLIF_SPEED)
    expect(button === '⏵' ? playing : running, 'and pressed again is a press of the run').toBe(on !== button)
  })

  it("leaves a run on its way to a link's step to go there", () => {
    const p = waitingFor(0, 1, 2)
    const leg = p.session.leg(CLIF_SPEED)
    leg.pending = 5
    startRun(leg, CLIF_SPEED, p.client, 5, () => undefined)
    p.posts()
    p.press('a', '⏵')
    expect([p.keyOfView('a'), leg.pending, leg.running, leg.playing]).toEqual([CLIF_SPEED, 5, true, false])
    expect(p.posts()).toEqual([])
  })

  it('⏵ acts on the run on screen while the new one has no frames, and pressed again ends there', () => {
    const p = waitingFor()
    p.press('a', '⏵')
    expect(shown(p)).toEqual([CLIF, 1, true, false])
    p.press('a', '⏵')
    p.frames(CLIF_SPEED, null, [0, 1])
    expect(shown(p), 'at rest again').toEqual([CLIF, 1, false, false])
    vi.advanceTimersByTime(SETTLE_MS)
    expect(shown(p)).toEqual([CLIF_SPEED, 0, false, false])
  })

  it('acts on the run on screen while a compile is awaited, the frames being of the program before', () => {
    const p = waitingFor(0, 1, 2)
    p.edit()
    p.press('a', '◀')
    expect(shown(p)).toEqual([CLIF, 0, false, false])
  })
})

describe('a ⏭ pressed while a view waits', () => {
  /** Whether `next` was run to its end since the last posts read, once `a` went to it. */
  const ranOn = (p: ReturnType<typeof page>, next: LegKey): boolean => {
    p.settle(next)
    expect(p.keyOfView('a')).toBe(next)
    return p.posts().includes(`run ${next} to its end`)
  }
  /** Two views leave `CLIF`, `a` for `to` and `b` for `CLIF_SPEED`, and `⏭` is pressed in `b`. */
  const pressedInB = (to: LegKey): Page => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.start()
    p.recording(CLIF)
    p.set('a', to)
    p.choose('b', CLIF_SPEED)
    p.press('b', '⏭')
    return p
  }

  it('runs the new run to its end, the old one being recorded whole', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_2)
    p.press('a', '⏭')
    expect(p.toEndOn('a')).toBe(true)
    expect(ranOn(p, RXM_2)).toBe(true)
    const leg = p.session.leg(RXM_2)
    expect([leg.running, leg.hist.currentStep, p.headTold(RXM_2)], 'told as it started').toEqual([true, 2, 0])
    p.frames(RXM_2, 'ended', 3)
    expect([leg.running, leg.hist.currentStep]).toEqual([false, 3])
  })

  it('goes to the end of a new run recorded whole at once', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.press('a', '⏭')
    p.listing(CLIF_SPEED)
    p.posts()
    p.frames(CLIF_SPEED, 'ended', [0, 1, 2, 3])
    const leg = p.session.leg(CLIF_SPEED)
    expect([leg.running, leg.hist.currentStep]).toEqual([false, 3])
    expect(p.posts()).toEqual([`drop ${CLIF}`])
  })

  it('is taken as a press, and not as the end of the ⏭ that was under way at the choice', () => {
    const p = page([['a', 'clif', CLIF]])
    p.start()
    p.recording(CLIF)
    p.press('a', '⏭')
    p.choose('a', CLIF_SPEED)
    p.posts()
    p.press('a', '⏭')
    expect([p.toEndOn('a'), p.posts()]).toEqual([true, []])
    expect(ranOn(p, CLIF_SPEED)).toBe(true)
  })

  it('is kept when the line changes again', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_1)
    p.press('a', '⏭')
    p.choose('a', RXM_2)
    expect(ranOn(p, RXM_2)).toBe(true)
  })

  it('runs the run on screen when the line changes back, and not the next one', () => {
    const p = page([['a', 'rxm', RXM]])
    p.start()
    p.recording(RXM)
    p.choose('a', RXM_2)
    p.press('a', '⏭')
    p.choose('a', RXM)
    expect(p.posts()).toContain(`run ${RXM} to its end`)
    p.press('a', '⏭')
    expect(p.toEndOn('a'), 'one press ends it').toBe(false)
    p.choose('a', RXM_2)
    expect(ranOn(p, RXM_2)).toBe(false)
  })

  it.each(['◀', '▶', '↺', '⏵'] as const)('is its view’s own: %s in another view of the run leaves it', (button) => {
    const p = pressedInB(CLIF_2)
    expect([p.toEndOn('a'), p.toEndOn('b')], 'on where it was pressed').toEqual([false, true])
    p.press('a', button)
    expect([p.toEndOn('a'), p.toEndOn('b')]).toEqual([false, true])
    p.posts()
    p.recording(CLIF_SPEED)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([CLIF, CLIF_SPEED])
    expect(p.posts()).toEqual([`run ${CLIF_SPEED} to its end`])
    expect(p.session.leg(CLIF_SPEED).running).toBe(true)
  })

  it('pressed in two views of a run, runs the new run of each', () => {
    const p = pressedInB(CLIF_2)
    p.press('a', '⏭')
    expect([p.toEndOn('a'), p.toEndOn('b')]).toEqual([true, true])
    p.posts()
    p.recording(CLIF_SPEED)
    p.recording(CLIF_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([CLIF_2, CLIF_SPEED])
    expect(p.posts()).toEqual([`run ${CLIF_SPEED} to its end`, `run ${CLIF_2} to its end`, `drop ${CLIF}`])
  })

  it.each([
    ['a', 'b'],
    ['b', 'a'],
  ] as const)('gives way to a ⏵ pressed after it for the same new run: ⏭ in %s, ⏵ in %s', (first, second) => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.start()
    p.recording(CLIF)
    p.set('a', CLIF_SPEED)
    p.choose('b', CLIF_SPEED)
    p.press(first, '⏭')
    p.press(second, '⏵')
    p.recording(CLIF_SPEED)
    const { playing, running } = p.session.leg(CLIF_SPEED)
    expect([p.keyOfView('a'), p.keyOfView('b'), playing, running]).toEqual([CLIF_SPEED, CLIF_SPEED, true, false])
  })

  it('runs a new run that another view has been on since before it had frames', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.open('b', 'rxm', RXM_2)
    p.choose('a', RXM_2)
    p.press('a', '⏭')
    p.posts()
    p.recording(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM_2])
    expect(p.posts()).toEqual([`run ${RXM_2} to its end`, `drop ${RXM}`])
  })

  it('pressed in a view that stays, runs the run on screen, and leaves the ⏭ of a view that waits', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.start()
    p.recording(RXM)
    p.choose('b', RXM_2)
    p.press('b', '⏭')
    expect(p.posts(), 'asked of the view it was pressed in').not.toContain(`run ${RXM} to its end`)
    p.press('a', '⏭')
    expect(p.posts()).toEqual([`run ${RXM} to its end`])
    p.recording(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM, RXM_2])
    expect(p.posts()).toEqual([`run ${RXM_2} to its end`])
  })

  it.each(['⏵', '⏭'] as const)('taken back, leaves %s on in the run on screen for a view that stays', (button) => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.start()
    p.recording(CLIF)
    p.choose('b', CLIF_SPEED)
    p.press('b', '⏭')
    p.press('a', button)
    const goesOn = () => [p.session.leg(CLIF).playing, p.session.leg(CLIF).running]
    const on = [button === '⏵', button === '⏭']
    expect(goesOn(), 'precondition').toEqual(on)
    p.posts()
    p.press('b', '⏭')
    expect([goesOn(), p.posts()]).toEqual([on, []])
    p.settle(CLIF_SPEED)
    expect([p.keyOfView('a'), p.keyOfView('b'), ...goesOn()]).toEqual([CLIF, CLIF_SPEED, ...on])
    expect(p.session.leg(CLIF_SPEED).running, 'and the new run is not run to its end').toBe(false)
  })

  it('goes with the view it was pressed in, and is then off in the others', () => {
    const p = pressedInB(CLIF_SPEED)
    p.close('b')
    expect(p.toEndOn('a')).toBe(false)
    expect(ranOn(p, CLIF_SPEED)).toBe(false)
  })

  it('goes with a view parked while another stays on the run, and is off in it when it is back', () => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.press('a', '⏭')
    p.park('a', true)
    p.park('a', false)
    expect([p.keyOfView('a'), p.toEndOn('a')]).toEqual([CLIF, false])
    p.posts()
    expect(ranOn(p, CLIF_SPEED)).toBe(false)
  })

  it('taken back in its view, leaves that of another view to it', () => {
    const p = pressedInB(CLIF_2)
    p.press('a', '⏭')
    p.press('b', '⏭')
    expect([p.toEndOn('a'), p.toEndOn('b')]).toEqual([true, false])
    p.posts()
    p.settle(CLIF_SPEED)
    expect([p.keyOfView('a'), p.keyOfView('b')], 'precondition: the other view leaves first').toEqual([
      CLIF,
      CLIF_SPEED,
    ])
    p.settle(CLIF_2)
    expect(p.keyOfView('a')).toBe(CLIF_2)
    expect(p.posts()).toEqual([`run ${CLIF_2} to its end`, `drop ${CLIF}`])
  })

  it('goes with the program it was pressed on', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_2)
    p.press('a', '⏭')
    p.start()
    expect(ranOn(p, RXM_2)).toBe(false)
  })

  it.each([
    ['', false],
    [', another program put in meanwhile', true],
  ])('goes with a view parked by another arrangement and put back%s', (_, edited) => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.press('a', '⏭')
    p.park('a', true)
    if (edited) p.start()
    p.posts()
    p.park('a', false)
    expect(ranOn(p, CLIF_SPEED)).toBe(false)
    expect([p.toEndOn('a'), p.session.leg(CLIF_SPEED).hist.currentStep]).toEqual([false, 0])
  })
})

/** `⏵` plays the run on screen meanwhile, as in any view, and the new run once its view goes there. */
describe('a ⏵ pressed while a view waits', () => {
  /** `a` waits on `RXM`'s run of two steps for `RXM_2`, which `b` has been on since before that had frames. */
  const waitingForB = (): Page => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.open('b', 'rxm', RXM_2)
    p.choose('a', RXM_2)
    return p
  }
  const playing = (p: Page, ...keys: LegKey[]): boolean[] => keys.map((key) => p.session.leg(key).playing)

  it('plays a new run that another view has been on since before it had frames', () => {
    const p = waitingForB()
    p.press('a', '⏵')
    expect([p.keyOfView('a'), ...playing(p, RXM, RXM_2)], 'precondition').toEqual([RXM, true, false])
    p.recording(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, true])
  })

  /** The same page: that run is in `b` as it plays, and a view that arrives late is not to end the play. */
  it('or ⏭ there leaves a play already going on in the new run as it is', () => {
    const p = waitingForB()
    p.press('b', '⏵')
    p.press('a', '⏭')
    p.recording(RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect([p.session.leg(RXM_2).playing, p.session.leg(RXM_2).running]).toEqual([true, false])
  })

  it.each([
    ['⏵', false, false],
    ['◀', false, false],
    ['▶', false, false],
    ['⏭', false, true],
    ['↺', true, false],
  ] as const)('and then %s in it: the new run plays %s, and runs to its end %s', (button, plays, runs) => {
    const p = waitingForB()
    p.press('a', '⏵')
    p.press('a', button)
    p.settle(RXM_2)
    expect(p.keyOfView('a')).toBe(RXM_2)
    const { playing, running } = p.session.leg(RXM_2)
    expect([playing, running]).toEqual([plays, runs])
  })

  /** `c` stays on the run `a` leaves. */
  it('ends with the play it began, and does not come back with one begun since in another view', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['c', 'rxm', RXM],
    ])
    p.run()
    p.open('b', 'rxm', RXM_2)
    p.choose('a', RXM_2)
    p.press('a', '⏵')
    for (let i = 0; i < 4; i++) p.tick()
    expect(playing(p, RXM), 'precondition: the run is over').toEqual([false])
    p.press('c', '↺')
    p.press('c', '⏵')
    p.recording(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('c')]).toEqual([RXM_2, RXM])
    expect(playing(p, RXM, RXM_2)).toEqual([true, false])
  })

  it('does not start the new run once its own is over', () => {
    const p = waitingForB()
    p.press('a', '⏵')
    for (let i = 0; i < 4; i++) p.tick()
    expect(playing(p, RXM), 'precondition: the run is over').toEqual([false])
    p.settle(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, false])
  })

  /** `waitingForB`, `a`'s run stepped to its last step, where `⏵` has nothing to play and ends at once. */
  const pressedAtTheEnd = (): Page => {
    const p = waitingForB()
    p.press('a', '▶')
    p.press('a', '▶')
    const { hist, done } = p.session.leg(RXM)
    expect([done, hist.currentStep], 'precondition: on the last step').toEqual(['ended', hist.newestStep])
    p.press('a', '⏵')
    p.tick()
    p.tick()
    expect(playing(p, RXM), 'precondition: the play has ended').toEqual([false])
    return p
  }

  it('starts the new run where its own had nothing left to play at the press', () => {
    const p = pressedAtTheEnd()
    p.settle(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, true])
  })

  /** On the newest step of a run that still records, `⏵` holds for the next one: it has a play, and goes with it. */
  it('does not start the new run where its own had more to record at the press, once that play is over', () => {
    const p = page([['a', 'rxm', RXM]])
    p.start()
    p.recording(RXM)
    p.open('b', 'rxm', RXM_2)
    p.choose('a', RXM_2)
    p.press('a', '▶')
    p.press('a', '▶')
    const { hist, done } = p.session.leg(RXM)
    expect([done, hist.currentStep, hist.newestStep], 'precondition: on the newest step, more to come').toEqual([
      null,
      2,
      2,
    ])
    p.press('a', '⏵')
    p.frames(RXM, 'ended', 3)
    for (let i = 0; i < 4; i++) p.tick()
    expect([p.session.leg(RXM).hist.currentStep, ...playing(p, RXM)], 'precondition: played to its end').toEqual([
      3,
      false,
    ])
    p.settle(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, false])
  })

  it.each(['◀', '▶'] as const)('and then %s takes that press back', (button) => {
    const p = pressedAtTheEnd()
    p.press('a', button)
    p.settle(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, false])
  })

  it('plays the run on screen for a view that stays on it too, which plays on', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.start()
    p.recording(RXM)
    p.choose('a', RXM_2)
    p.press('a', '⏵')
    p.recording(RXM_2)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([RXM_2, RXM])
    expect(playing(p, RXM, RXM_2)).toEqual([true, true])
  })

  it('is kept when the line changes again', () => {
    const p = waitingForB()
    p.choose('a', RXM_1)
    p.press('a', '⏵')
    p.choose('a', RXM_2)
    p.recording(RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, true])
  })

  it('plays on when the line changes back, and starts no other run that a view is on after that', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM_2],
    ])
    p.run()
    p.choose('a', RXM_1)
    p.press('a', '⏵')
    p.choose('a', RXM)
    expect([p.keyOfView('a'), ...playing(p, RXM)]).toEqual([RXM, true])
    p.choose('a', RXM_2)
    expect([p.keyOfView('a'), ...playing(p, RXM_2)]).toEqual([RXM_2, false])
  })
})

describe('two views that leave different runs for one', () => {
  /** `a` on `CLIF` and `b` on `CLIF_2`, both recording; `first` is done, and then `CLIF_SPEED` chosen in both. */
  const leaving = (first: (p: Page) => void = () => undefined): Page => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF_2],
    ])
    p.start()
    p.recording(CLIF)
    p.recording(CLIF_2)
    first(p)
    p.set('a', CLIF_SPEED)
    p.choose('b', CLIF_SPEED)
    return p
  }
  /** Whether `⏵` and `⏭` are on in the new run, once both views went to it at its first frames. */
  const goesOn = (p: Page): boolean[] => {
    p.recording(CLIF_SPEED)
    expect([p.keyOfView('a'), p.keyOfView('b')]).toEqual([CLIF_SPEED, CLIF_SPEED])
    const { playing, running } = p.session.leg(CLIF_SPEED)
    return [playing, running]
  }
  const ORDERS = [
    ['a', 'b'],
    ['b', 'a'],
  ] as const

  it.each(ORDERS)(
    'go on there as the last press while they waited says, %s being pressed first and then %s',
    (x, y) => {
      const toEnd = leaving()
      toEnd.press(x, '⏵')
      toEnd.press(y, '⏭')
      expect(goesOn(toEnd), '⏭ last').toEqual([false, true])
      const play = leaving()
      play.press(x, '⏭')
      play.press(y, '⏵')
      expect(goesOn(play), '⏵ last').toEqual([true, false])
    },
  )

  it.each(ORDERS)('go on there as a press in %s says, not as %s did, which played before', (x, y) => {
    const p = leaving((at) => at.press(y, '⏵'))
    p.press(x, '⏭')
    expect(goesOn(p)).toEqual([false, true])
  })
})

describe('a wish that changes before its run is ready', () => {
  it('goes from the first line to the third when two changes come before an answer', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    const held = new Set<LegKey | undefined>()
    const step = (act: () => void) => {
      act()
      held.add(p.keyOfView('a'))
    }

    step(() => p.choose('a', RXM_1))
    step(() => p.choose('a', RXM_2))
    // Posted before the worker heard the drop.
    step(() => p.legReady(RXM_1))
    step(() => p.frames(RXM_1, 'ended'))
    step(() => p.legReady(RXM_2))
    step(() => p.frames(RXM_2, 'ended'))
    expect(p.posts()).toEqual([`ensure ${RXM_1} at 0`, `drop ${RXM_1}`, `ensure ${RXM_2} at 0`, `drop ${RXM}`])
    expect([...held]).toEqual([RXM, RXM_2])
    expect(p.session.legs.has(RXM_1)).toBe(false)
  })

  it('moves no view by a timer set for a line since changed', () => {
    const p = page([['a', 'rxm', RXM]], [RXM])
    p.run()
    p.choose('a', RXM_1)
    p.legReady(RXM_1)
    vi.advanceTimersByTime(100)
    // Without the `reconcile` that would drop the run: the timer itself has to ask what is wanted.
    p.set('a', RXM_2)
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.keyOfView('a')).toBe(RXM)
    expect(p.moves()).toBe(0)
  })

  it('leaves no timer running for a view closed while it waits', () => {
    const p = page([['a', 'tm', TM_UNARY]], [TM_UNARY])
    p.run()
    p.choose('a', TM_SYMBOLIC)
    p.legReady(TM_SYMBOLIC)
    expect(vi.getTimerCount(), 'precondition').toBe(1)
    p.close('a')
    expect(vi.getTimerCount()).toBe(0)
  })

  it('takes nothing of a dropped run for the same run asked for again', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.choose('a', CLIF)
    p.choose('a', CLIF_SPEED)
    expect(p.posts()).toEqual([`ensure ${CLIF_SPEED} at 0`, `drop ${CLIF_SPEED}`, `ensure ${CLIF_SPEED} at 1`])

    p.frames(CLIF_SPEED, 'ended', 7, 0)
    expect(p.session.leg(CLIF_SPEED).hist.length, 'the first run, from before the drop').toBe(0)
    expect(p.keyOfView('a')).toBe(CLIF)
    p.whole(CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
  })

  /** The worker is told to drop it at the compile, and the page lets it go once its view has left. */
  it('takes nothing of a run left with an old program for the same run asked for again', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.edit()
    expect(p.post(), 'precondition: the compile carries both').toEqual([CLIF_SPEED, CLIF])
    p.compiled()
    expect(p.posts(), 'precondition').toEqual([`ensure ${CLIF_SPEED} at 0`, `drop ${CLIF}`])
    p.whole(CLIF_SPEED)
    expect([p.keyOfView('a'), p.session.legs.has(CLIF)], 'precondition').toEqual([CLIF_SPEED, false])

    p.choose('a', CLIF)
    // Posted before the worker heard the drop.
    p.listing(CLIF, null, 0)
    p.frames(CLIF, 'ended', [0, 1, 2], 0)
    expect([p.posts(), p.keyOfView('a'), p.session.leg(CLIF).hist.length]).toEqual([
      [`ensure ${CLIF} at 1`],
      CLIF_SPEED,
      0,
    ])
  })
})

/** An edit ends a link's steps, and the view that is on the way to one can show a run other than the one chosen. */
describe("a link's step for a run that is chosen no longer at the next edit", () => {
  it('is gone from a run its view goes on showing over a program that does not compile', () => {
    const p = page([['a', 'tm', TM_BINARY]])
    p.link({ [TM_BINARY]: 5 })
    p.frames(TM_BINARY, null)
    expect(p.stepText('a'), 'precondition').toContain('going to step 5 from the link')
    p.set('a', TM_SYMBOLIC)
    p.edit()
    p.post()
    p.deliver(noSessionReply(p.client.gen))
    p.set('a', TM_BINARY)
    p.start()
    p.frames(TM_BINARY, null)
    expect(p.keyOfView('a'), 'precondition').toBe(TM_BINARY)
    expect(p.stepText('a')).not.toContain('link')
  })

  it('is gone from a run let go of after the edit and asked for again', () => {
    const p = page([['a', 'clif', CLIF]])
    p.link({ [CLIF]: 3 })
    p.recording(CLIF)
    p.choose('a', CLIF_SPEED)
    expect(p.stepText('a'), 'precondition').toContain('going to step 3 from the link')
    p.start()
    p.whole(CLIF_SPEED)
    expect(p.session.legs.has(CLIF), 'precondition').toBe(false)
    // By a program put in while the view is hidden: chosen in the view, a listing ends its link's step.
    p.park('a', true)
    p.set('a', CLIF)
    p.start()
    p.park('a', false)
    p.recording(CLIF)
    expect(p.keyOfView('a'), 'precondition').toBe(CLIF)
    expect(p.stepText('a')).not.toContain('link')
  })
})

/** A run dropped because its view is hidden is the same run to a person once the view is back. */
describe("a link's step whose view is hidden on the way there", () => {
  const KINDS = [
    ['clif', CLIF],
    ['asm', X86],
  ] as const

  /** `key`'s first two steps, and the `result` that lets a link's run start. */
  const record = (p: ReturnType<typeof page>, key: LegKey): void => {
    p.recording(key)
    p.result({ [key]: null })
  }
  /** A page a link to step 3 of `key`'s run opened, which is on the way there. */
  const onTheWay = (kind: 'clif' | 'asm', key: LegKey) => {
    const p = page([['a', kind, key]])
    p.link({ [key]: 3 })
    record(p, key)
    expect(p.posts(), 'precondition').toEqual([`run ${key} to 3`])
    return p
  }

  it.each(KINDS)('the %s view goes on to it when it is back', (kind, key) => {
    const p = onTheWay(kind, key)
    p.park('a', true)
    p.park('a', false)
    expect(p.posts()).toEqual([`drop ${key}`, `ensure ${key} at 1`])
    p.recording(key)
    expect(p.stepText('a')).toContain('going to step 3 from the link')
    p.result({ [key]: null })
    expect(p.posts()).toEqual([`run ${key} to 3`])
    p.frames(key, null, 3)
    p.frames(key, null, 4)
    expect(p.session.leg(key).hist.currentStep).toBe(3)
    expect(p.linkSteps()).toEqual({})
  })

  it.each(KINDS)('a link made with the %s view hidden, or just back, passes it on', (kind, key) => {
    const p = onTheWay(kind, key)
    p.park('a', true)
    expect(p.linkSteps()).toEqual({ [key]: 3 })
    p.park('a', false)
    expect(p.linkSteps(), 'just back').toEqual({ [key]: 3 })
    p.park('a', true)
    expect(p.linkSteps(), 'hidden again').toEqual({ [key]: 3 })
  })

  it.each([
    ['listing', 'clif', CLIF, CLIF_SPEED],
    ['target', 'asm', X86, ARM64],
  ] as const)('another %s chosen meanwhile ends it', (_, kind, key, other) => {
    const p = onTheWay(kind, key)
    p.park('a', true)
    p.choose('a', other)
    expect(p.linkSteps()).toEqual({})
    p.choose('a', key)
    p.park('a', false)
    record(p, key)
    expect(p.posts(), 'nor does the first one chosen again bring it back').toEqual([
      `drop ${key}`,
      `ensure ${key} at 1`,
    ])
    expect(p.linkSteps()).toEqual({})
  })

  it('another listing chosen in the view ends it, the run it leaves being dropped after the choice', () => {
    const p = onTheWay('clif', CLIF)
    p.choose('a', CLIF_SPEED)
    p.whole(CLIF_SPEED)
    expect([p.keyOfView('a'), p.session.legs.has(CLIF)], 'precondition').toEqual([CLIF_SPEED, false])
    expect(p.linkSteps()).toEqual({})
    p.choose('a', CLIF)
    p.posts()
    record(p, CLIF)
    expect(p.posts()).toEqual([])
    expect(p.linkSteps()).toEqual({})
  })

  it.each([
    ['after it compiles', false],
    ['while it compiles', true],
  ])('an edit ends it, the view being back %s', (_, early) => {
    const p = onTheWay('clif', CLIF)
    p.park('a', true)
    p.edit()
    expect(p.linkSteps()).toEqual({})
    p.post()
    if (early) p.park('a', false)
    p.compiled()
    p.park('a', false)
    p.posts()
    record(p, CLIF)
    expect(p.posts()).toEqual([])
    expect(p.stepText('a')).not.toContain('link')
    expect(p.linkSteps()).toEqual({})
  })

  it('a new link ends it, and takes the view to its own step where it shows one', () => {
    const p = onTheWay('clif', CLIF)
    p.park('a', true)
    p.link({ [CLIF]: 5 })
    p.park('a', false)
    p.posts()
    record(p, CLIF)
    expect(p.posts(), 'a link that shows no clif view').toEqual([])

    p.link({ [CLIF]: 4 })
    p.park('a', true)
    p.edit()
    p.park('a', false)
    p.link({ [CLIF]: 5 })
    record(p, CLIF)
    expect(p.posts(), 'one that shows it').toEqual([`run ${CLIF} to 5`])
  })

  it.each(KINDS)('it outlasts the %s view being hidden before the compile answers', (kind, key) => {
    const p = page([['a', kind, key]])
    p.link({ [key]: 3 }, () => p.park('a', true))
    expect(p.linkSteps(), 'and is no other run’s').toEqual({ [key]: 3 })
    p.park('a', false)
    p.posts()
    record(p, key)
    expect(p.posts()).toEqual([`run ${key} to 3`])
  })

  it('a view first shown once the compile is out is not taken there', () => {
    const p = page([['a', 'clif', CLIF]])
    p.park('a', true)
    p.link({ [CLIF]: 3 }, () => p.park('a', false))
    record(p, CLIF)
    expect(p.posts()).toEqual([])
    expect(p.linkSteps()).toEqual({})
  })
})

describe('what is asked for and dropped', () => {
  it('asks once for a key two views want', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM],
    ])
    p.edit()
    expect(p.post()).toEqual([RXM])
    p.compiled()
    p.whole(RXM)
    p.posts()

    p.set('a', RXM_2)
    p.set('b', RXM_2)
    p.legs.reconcile()
    p.legs.reconcile()
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
  })

  it('makes and asks for an llvm view a leg of its own, and for no rxm leg', () => {
    const p = page([['a', 'llvm', LLVM_1]], [RXM])
    p.edit()
    expect(p.post()).toEqual([RXM, LLVM_1])
    expect([...p.session.legs.keys()].sort()).toEqual([LLVM_1, RXM])
    p.compiled()
    p.whole(LLVM_1)
    p.posts()

    p.choose('a', LLVM_2)
    expect(p.posts()).toEqual([`ensure ${LLVM_2} at 0`])
    expect(p.session.legs.has(LLVM_2)).toBe(true)
  })

  it.each([
    ['clif', CLIF],
    ['llvm', LLVM],
  ] as const)('a %s listing asked for beside the program comes up with its first step', (kind, key) => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.open('b', kind, key)
    expect(p.posts()).toEqual([`ensure ${key} at 0`])
    p.listing(key)
    expect(p.session.programOf(key), 'no listing with no step marked').toBeNull()
    p.frames(key, null)
    expect(p.session.programOf(key)).not.toBeNull()
  })

  it("compiles the wanted legs in the results line's order, whatever the views' order", () => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'lambda', LAMBDA_KEY],
      ['c', 'clif', CLIF],
      ['d', 'llvm', LLVM_2],
      ['e', 'tm', TM_BINARY],
      ['f', 'rxm', RXM],
    ])
    p.edit()
    expect(p.post()).toEqual([RXM, TM_BINARY, CLIF, X86, LLVM_2])
    expect([...p.session.legs.keys()].sort()).toEqual([CLIF, LLVM_2, RXM, TM_BINARY, X86].sort())
  })

  it('asks nothing while a compile is awaited, and asks after its compiled', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.edit()
    expect(p.post()).toEqual([RXM])
    p.choose('a', RXM_2)
    expect(p.posts()).toEqual([])
    expect([...p.session.legs.keys()]).toEqual([RXM])

    p.compiled()
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
    expect(p.keyOfView('a')).toBe(RXM)
    p.legReady(RXM_2)
    p.frames(RXM_2, 'ended')
    expect(p.keyOfView('a')).toBe(RXM_2)
  })

  it('moves no view while a compile is awaited, which may not carry the run it would move to', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM_2],
    ])
    p.run()
    p.edit()
    p.close('b')
    expect(p.post()).toEqual([RXM])
    p.choose('a', RXM_2)
    expect(p.keyOfView('a'), 'though the old program has that run whole').toBe(RXM)
    p.deliver({ kind: 'clif-load', state: 'loading' })
    expect(p.keyOfView('a'), 'nor at the one kind of reply that can come meanwhile').toBe(RXM)

    p.compiled()
    expect(p.keyOfView('a')).toBe(RXM)
    expect(p.session.leg(RXM).hist.length, 'and it is not blank').toBeGreaterThan(0)
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 0`])
    p.legReady(RXM_2)
    p.frames(RXM_2, 'ended')
    expect(p.keyOfView('a')).toBe(RXM_2)
  })

  it('drops nothing while a compile is awaited, and drops after its compiled', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'clif', CLIF],
    ])
    p.run()
    p.edit()
    p.post()
    p.close('b')
    expect(p.posts()).toEqual([])
    p.compiled()
    expect(p.posts()).toEqual([`drop ${CLIF}`])
    expect(p.session.legs.has(CLIF)).toBe(false)
  })

  it('keeps the runs of the results line, whether or not a view shows them', () => {
    const p = page(
      [
        ['a', 'rxm', RXM],
        ['b', 'tm', TM_UNARY],
      ],
      [RXM, TM_UNARY],
    )
    p.run()
    p.close('a')
    p.close('b')
    expect(p.posts()).toEqual([])
    expect([...p.session.legs.keys()]).toEqual([RXM, TM_UNARY])
  })

  it('a view parked in another arrangement keeps no leg, and asks for its own when it is back', () => {
    const p = page([
      ['a', 'rxm', RXM],
      ['b', 'rxm', RXM_2],
    ])
    p.run()
    p.park('b', true)
    expect(p.posts()).toEqual([`drop ${RXM_2}`])
    expect(p.session.legs.has(RXM_2)).toBe(false)
    p.park('b', false)
    expect(p.posts()).toEqual([`ensure ${RXM_2} at 1`])
    expect(p.keyOfView('b')).toBe(RXM_2)
  })

  it("drops a run's owner column with the last leg on that rxm program or machine", () => {
    const p = page([
      ['a', 'rxm', RXM_2],
      ['b', 'clif', CLIF_2],
      ['c', 'tm', TM_UNARY],
    ])
    p.run()
    p.close('a')
    expect(p.session.legs.has(RXM_2)).toBe(false)
    expect(p.index()?.nodeForInstr(RXM_2, 0), 'a clif view still lists that program').toBe(99)
    p.close('b')
    expect(p.index()?.nodeForInstr(RXM_2, 0)).toBeNull()
    expect(p.index()?.nodeForState(TM_UNARY, 0)).toBe(99)
    p.close('c')
    expect(p.index()?.nodeForState(TM_UNARY, 0)).toBeNull()
  })
})

/**
 * **A RUN'S RING AND THE WORKER'S BOOKS FOR IT HAVE ONE BUDGET**: in a ring smaller than the run's first fill, step 0
 * would go once the head left it, or while the ring followed.
 */
describe('how much history each run has', () => {
  /** Whether `hist`, emptied by this, has a budget of `bytes`: what it lets go by is the frames before its newest. */
  const keepsTo = (hist: History<unknown>, bytes: number): boolean => {
    const evicts = (size: number): boolean => {
      hist.clear()
      hist.follow(true)
      hist.push(null, size)
      hist.push(null, 1)
      return hist.evicted
    }
    return !evicts(bytes) && evicts(bytes + 1)
  }
  /** Which of `budgets` each run's ring has. **IT EMPTIES THE RINGS.** */
  const ringsOf = (p: ReturnType<typeof page>, budgets: readonly number[]) =>
    Object.fromEntries(
      [...p.session.legs].map(([key, { hist }]) => [
        key,
        budgets.find((bytes) => keepsTo(hist as History<unknown>, bytes)),
      ]),
    )

  /** A view of each kind but llvm, and the results line's own two runs, one run a kind: with λ's, five whole histories. */
  const today = () => {
    const p = page(
      [
        ['a', 'rxm', RXM],
        ['b', 'rxm', RXM],
        ['c', 'tm', TM_SYMBOLIC],
        ['d', 'clif', CLIF],
        ['e', 'asm', X86],
      ],
      [RXM, TM_SYMBOLIC],
    )
    p.session.leg(LAMBDA_KEY)
    p.run()
    return p
  }
  /** Choose other flags for every kind, for each view of it and the results line's own run at once. */
  const chooseAll = (p: ReturnType<typeof page>): void => {
    for (const id of ['rxm', 'a', 'b']) p.set(id, RXM_2)
    for (const id of ['tm', 'c']) p.set(id, TM_BINARY)
    p.set('d', CLIF_2)
    p.set('e', X86_2)
    p.legs.reconcile()
  }

  it('is a whole one for each of five runs, at a switch too', () => {
    const p = today()
    chooseAll(p)
    expect(p.posts().filter((post) => post.startsWith('ensure'))).toHaveLength(4)
    expect([...p.session.legs.keys()].length, 'precondition: the runs left are held too').toBe(9)
    for (const key of [RXM_2, TM_BINARY]) p.legReady(key)
    for (const key of [CLIF_2, X86_2]) p.recording(key)
    expect(p.namedBudget()).toBe(false)
    const keys = [LAMBDA_KEY, RXM, RXM_2, TM_SYMBOLIC, TM_BINARY, CLIF, CLIF_2, X86, X86_2]
    expect(ringsOf(p, [HISTORY_BYTES])).toEqual(Object.fromEntries(keys.map((key) => [key, HISTORY_BYTES])))
  })

  it('is a whole one for each of them at an edit in the middle of a switch, which records the runs left too', () => {
    const p = today()
    chooseAll(p)
    p.edit()
    expect(p.post().length, 'precondition: more runs than five').toBeGreaterThan(5)
    p.compiled()
    for (const key of [CLIF_2, X86_2]) p.recording(key)
    expect(p.namedBudget()).toBe(false)
    const keys = [LAMBDA_KEY, RXM, RXM_2, TM_SYMBOLIC, TM_BINARY, CLIF_2, X86_2]
    expect(ringsOf(p, [HISTORY_BYTES])).toEqual(Object.fromEntries(keys.map((key) => [key, HISTORY_BYTES])))
  })

  it('is a sixth of the total for a sixth run, and for the other five from the next edit', () => {
    const p = today()
    const sixth = legBudget(6)
    const budgets = [HISTORY_BYTES, sixth]
    p.open('f', 'rxm', RXM_1)
    p.legReady(RXM_1)
    expect(p.budgetOf(RXM_1)).toBe(sixth)
    const five = { [LAMBDA_KEY]: 0, [RXM]: 0, [TM_SYMBOLIC]: 0, [CLIF]: 0, [X86]: 0 }
    const each = (bytes: number) => Object.fromEntries(Object.keys(five).map((key) => [key, bytes]))
    expect(ringsOf(p, budgets)).toEqual({ ...each(HISTORY_BYTES), [RXM_1]: sixth })

    p.edit()
    p.post()
    p.compiled()
    expect(Object.keys(five).map(p.budgetOf)).toEqual(Object.values(each(sixth)))
    expect(ringsOf(p, budgets), 'the clif and asm rings still have the rows of the old program').toEqual({
      ...each(sixth),
      [RXM_1]: sixth,
      [CLIF]: HISTORY_BYTES,
      [X86]: HISTORY_BYTES,
    })
    p.whole(CLIF)
    p.whole(X86)
    expect(ringsOf(p, budgets)).toEqual({ ...each(sixth), [RXM_1]: sixth })
  })

  it('is a sixth of the total for the sixth run that an llvm view beside the other kinds is, the total as it was', () => {
    const p = today()
    p.open('f', 'llvm', LLVM)
    p.recording(LLVM)
    expect(p.budgetOf(LLVM)).toBe(legBudget(6))
    expect(ringsOf(p, [HISTORY_BYTES, legBudget(6)])[LLVM]).toBe(legBudget(6))
    p.edit()
    p.post()
    p.compiled()
    expect([...p.session.legs.keys()].map(p.budgetOf)).toEqual(Array(6).fill(legBudget(6)))
    expect(6 * legBudget(6)).toBeLessThanOrEqual(5 * HISTORY_BYTES)
  })

  it.each<[how: string, key: LegKey, runs: number, does: (p: Page) => void]>([
    [
      'a TM run asked for',
      TM_BINARY,
      7,
      (p) => {
        p.open('g', 'tm', TM_BINARY)
        p.legReady(TM_BINARY)
      },
    ],
    [
      'a clif run chosen',
      CLIF_2,
      6,
      (p) => {
        p.choose('d', CLIF_2)
        p.whole(CLIF_2)
      },
    ],
    [
      'an asm run chosen',
      X86_2,
      6,
      (p) => {
        p.choose('e', X86_2)
        p.whole(X86_2)
      },
    ],
    [
      'a clif run whose package is loaded again',
      CLIF_2,
      7,
      (p) => {
        p.choose('d', CLIF_2)
        p.deliver({ kind: 'clif-load', state: 'failed', error: 'offline' })
        p.open('g', 'tm', TM_BINARY)
        p.legs.retry('clif')
        p.whole(CLIF_2)
      },
    ],
    [
      'an asm run whose package is loaded again',
      X86_2,
      7,
      (p) => {
        p.choose('e', X86_2)
        p.deliver({ kind: 'asm-load', target: 'x86-64', state: 'failed', error: 'offline' })
        p.open('g', 'tm', TM_BINARY)
        p.legs.retry('x86-64')
        p.whole(X86_2)
      },
    ],
    [
      'a run hidden and shown again once another is gone',
      CLIF,
      6,
      (p) => {
        p.open('g', 'tm', TM_BINARY)
        p.start()
        p.whole(CLIF)
        p.park('d', true)
        p.close('g')
        p.park('d', false)
        p.whole(CLIF)
      },
    ],
    ['an rxm run after an edit', RXM, 6, (p) => p.start()],
    ['a TM run after an edit', TM_SYMBOLIC, 6, (p) => p.start()],
    [
      'a clif run whose rows were held across an edit',
      CLIF,
      6,
      (p) => {
        p.start()
        p.whole(CLIF)
      },
    ],
    [
      'a run taken back to step 0 once a seventh is there',
      RXM_1,
      6,
      (p) => {
        p.legReady(RXM_1)
        p.open('g', 'tm', TM_BINARY)
        rewindLeg(p.session.leg(RXM_1))
      },
    ],
  ])('is the same in the ring as in the worker for %s', (_, key, runs, does) => {
    const p = today()
    p.open('f', 'rxm', RXM_1)
    does(p)
    expect({ worker: p.budgetOf(key), ring: ringsOf(p, [p.budgetOf(key)])[key] }).toEqual({
      worker: legBudget(runs),
      ring: legBudget(runs),
    })
  })
})

describe('across a compile', () => {
  it.each([
    ['rxm', RXM, RXM_2],
    ['clif', CLIF, CLIF_SPEED],
  ] as const)(
    'an edit in the middle of a switch keeps the view on its old run until the new one is ready: %s',
    (kind, was, next) => {
      const p = page([['a', kind, was]])
      p.run()
      p.choose('a', next)
      p.edit()
      expect(p.post(), 'the new run, then the one on screen').toEqual([next, was])
      p.compiled()
      expect(p.keyOfView('a'), 'at the compile').toBe(was)
      expect(p.session.leg(was).hist.length, 'and it is not blank').toBeGreaterThan(0)
      vi.advanceTimersByTime(SETTLE_MS - 1)
      expect(p.keyOfView('a'), 'before the new run is ready').toBe(was)
      p.whole(next)
      expect(p.keyOfView('a')).toBe(next)
      expect(p.posts()).toEqual([`ensure ${next} at 0`, `drop ${was}`])
    },
  )

  it.each([
    ['tm', TM_SYMBOLIC, TM_BINARY],
    ['rxm', RXM, RXM_2],
  ] as const)('leaves out the old run of a view whose new one it is first to ask for: %s', (kind, was, next) => {
    const p = page([['a', kind, was]])
    p.run()
    p.set('a', next)
    p.edit()
    expect(p.post()).toEqual([next])
    p.compiled()
    expect(p.keyOfView('a'), 'at its first step, which came with the compile').toBe(next)
    expect([...p.session.legs.keys()]).toEqual([next])
  })

  it('carries the old run of an llvm view, which waits for the new listing', () => {
    const p = page([['a', 'llvm', LLVM]])
    p.run()
    p.set('a', LLVM_2)
    p.edit()
    expect(p.post()).toEqual([LLVM_2, LLVM])
  })

  describe('that was posted before the flags changed', () => {
    /** A clif view on the rows of the program before the edit, its flags changed since the compile was posted. */
    const changedInFlight = () => {
      const p = page([['a', 'clif', CLIF]])
      p.run()
      p.edit()
      expect(p.post(), 'precondition').toEqual([CLIF])
      p.choose('a', CLIF_SPEED)
      p.compiled()
      return p
    }

    it('takes the view from the rows it holds to the run chosen, at its first step', () => {
      const p = changedInFlight()
      expect(p.posts()).toEqual([`drop ${CLIF}`, `ensure ${CLIF_SPEED} at 0`])
      const held = p.session.programOf(CLIF)
      p.listing(CLIF)
      p.frames(CLIF, 'ended')
      expect(p.session.programOf(CLIF), 'what the worker had sent of the run left is not taken').toBe(held)
      expect(p.keyOfView('a')).toBe(CLIF)
      p.listing(CLIF_SPEED)
      p.frames(CLIF_SPEED, null)
      expect(p.keyOfView('a')).toBe(CLIF_SPEED)
      expect(p.posts(), 'dropped already').toEqual([])
    })

    it('does the same when the flags change while the rows are held for the program compiled', () => {
      const p = page([['a', 'clif', CLIF]])
      p.run()
      p.edit()
      p.post()
      p.compiled()
      p.posts()
      p.choose('a', CLIF_SPEED)
      expect(p.posts()).toEqual([`drop ${CLIF}`, `ensure ${CLIF_SPEED} at 0`])
      p.listing(CLIF_SPEED)
      p.frames(CLIF_SPEED, null)
      expect(p.keyOfView('a'), 'at its first step').toBe(CLIF_SPEED)
    })

    it('does the same for a run a rewind emptied, whose rows are still up', () => {
      const p = page([['a', 'clif', CLIF]])
      p.run()
      rewindLeg(p.session.leg(CLIF))
      p.choose('a', CLIF_SPEED)
      expect(p.posts()).toEqual([`drop ${CLIF}`, `ensure ${CLIF_SPEED} at 0`])
      expect(p.stepText('a')).toBe('step 0 …')
      p.choose('a', CLIF)
      expect(p.stepText('a'), 'and asked for again').toBe('step 0 …')
      p.choose('a', CLIF_SPEED)
      p.listing(CLIF_SPEED)
      p.frames(CLIF_SPEED, null)
      expect(p.keyOfView('a')).toBe(CLIF_SPEED)
    })

    it('keeps those rows across the next edit too', () => {
      const p = changedInFlight()
      p.edit()
      expect(p.post()).toEqual([CLIF_SPEED, CLIF])
      p.compiled()
      expect(p.session.programOf(CLIF)).not.toBeNull()
      expect(p.keyOfView('a')).toBe(CLIF)
    })

    it('asks for the run left again when the flags are changed back', () => {
      const p = changedInFlight()
      p.posts()
      p.choose('a', CLIF)
      expect(p.posts()).toEqual([`drop ${CLIF_SPEED}`, `ensure ${CLIF} at 1`])
      p.recording(CLIF)
      expect(p.session.leg(CLIF).hist.length).toBe(2)
    })
  })

  it('counts SETTLE_MS from the compile that carries the new run, not from before it', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_2)
    p.legReady(RXM_2)
    vi.advanceTimersByTime(100)
    p.edit()
    p.post()
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.keyOfView('a'), 'while the compile is awaited').toBe(RXM)
    p.compiled()
    vi.advanceTimersByTime(SETTLE_MS - 1)
    expect(p.keyOfView('a')).toBe(RXM)
    vi.advanceTimersByTime(1)
    expect(p.keyOfView('a')).toBe(RXM_2)
  })

  it('a timer from before a compile does not count after it', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_2)
    p.legReady(RXM_2)
    vi.advanceTimersByTime(200)
    p.edit()
    p.post()
    p.compiled()
    vi.advanceTimersByTime(100)
    expect(p.keyOfView('a')).toBe(RXM)
    vi.advanceTimersByTime(150)
    expect(p.keyOfView('a')).toBe(RXM_2)
  })

  it("does not take the old program's part of a new run for the new program's", () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.choose('a', CLIF_SPEED)
    p.listing(CLIF_SPEED)
    p.frames(CLIF_SPEED, null)
    p.edit()
    p.post()
    p.compiled()
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.session.leg(CLIF_SPEED).hist.length, 'precondition: held').toBe(1)
    expect(p.keyOfView('a')).toBe(CLIF)
    p.whole(CLIF_SPEED)
    expect(p.keyOfView('a')).toBe(CLIF_SPEED)
  })

  it('moves at the compile to a new run the program now declines', () => {
    const p = page([['a', 'tm', TM_UNARY]])
    p.run()
    p.choose('a', TM_BINARY)
    p.edit()
    p.post()
    p.compiled({ [TM_BINARY]: 'too wide' })
    expect(p.keyOfView('a')).toBe(TM_BINARY)
  })

  it('an llvm view holding its module across the edit waits for the new one and its run', () => {
    const p = page([['a', 'llvm', LLVM]])
    p.run()
    p.choose('a', LLVM_2)
    p.edit()
    p.post()
    p.compiled()
    expect(p.keyOfView('a')).toBe(LLVM)
    p.listing(LLVM_2)
    expect(p.keyOfView('a'), 'its run still out').toBe(LLVM)
    p.frames(LLVM_2, 'ended')
    expect(p.keyOfView('a')).toBe(LLVM_2)
  })

  it('a program put in with other flags takes its views to them, never to its run at the old ones', () => {
    const p = page([
      ['a', 'tm', TM_UNARY],
      ['b', 'clif', CLIF],
    ])
    p.run()
    p.set('a', TM_BINARY)
    p.set('b', CLIF_SPEED)
    p.edit()
    p.legs.reconcile()
    p.post()
    p.compiled()
    expect(p.keyOfView('a'), 'at its first step, which came with the compile').toBe(TM_BINARY)
    expect(p.keyOfView('b'), 'on the listing held across the edit').toBe(CLIF)
    p.listing(CLIF_SPEED)
    expect(p.keyOfView('b')).toBe(CLIF)
    p.frames(CLIF_SPEED, null)
    expect(p.keyOfView('b'), 'at its first step').toBe(CLIF_SPEED)
  })

  it.each([
    ['a program that does not compile', (gen: number) => noSessionReply(gen)],
    ['a worker that threw', (gen: number): RunReply => ({ kind: 'worker-error', gen, message: 'threw' })],
  ])('%s moves and asks nothing, and the next compile takes each view to its line', (_, reply) => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.choose('a', RXM_1)
    p.legReady(RXM_1)
    p.edit()
    p.post()
    p.posts()
    p.deliver(reply(p.client.gen))
    p.choose('a', RXM_2)
    vi.advanceTimersByTime(SETTLE_MS)
    expect(p.posts()).toEqual([])
    expect(p.keyOfView('a')).toBe(RXM)

    p.edit()
    expect(p.post(), 'with no old run left to keep').toEqual([RXM_2])
    p.compiled()
    expect(p.keyOfView('a')).toBe(RXM_2)
    expect([...p.session.legs.keys()]).toEqual([RXM_2])
  })

  it('a view opened over a program that does not compile says so', () => {
    const p = page([], [RXM])
    p.session.ensureLeg(LAMBDA_KEY)
    p.edit()
    p.post()
    p.deliver(noSessionReply(p.client.gen))
    p.open('a', 'clif', CLIF)
    expect(p.session.leg(CLIF).status).toEqual({ available: false, reason: 'not compiled' })
  })
})

describe('a package that did not load', () => {
  const failed = { kind: 'clif-load', state: 'failed' } as const
  const ready = { kind: 'clif-load', state: 'ready' } as const

  it('retry raises the epoch of every leg of the package whose load failed', () => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF_SPEED],
      ['c', 'rxm', RXM],
    ])
    p.start()
    p.deliver(failed)
    p.legs.retry('clif')
    expect(p.posts()).toEqual([`ensure ${CLIF} at 1`, `ensure ${CLIF_SPEED} at 1`])
    p.legs.retry('clif')
    expect(p.posts(), 'both already asked for').toEqual([])
    p.deliver(failed)
    p.legs.retry('clif')
    expect(p.posts()).toEqual([`ensure ${CLIF} at 2`, `ensure ${CLIF_SPEED} at 2`])
    p.whole(CLIF)
    expect(p.session.leg(CLIF).hist.length, 'the answer to the last ask is taken').toBe(1)
  })

  it("retry leaves the other target's run as it is", () => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'asm', ARM64],
    ])
    p.start()
    p.recording(X86)
    p.press('a', '⏵')
    p.tick()
    p.tick()
    const leg = p.session.leg(X86)
    const state = () => [leg.epoch, leg.hist.length, leg.hist.currentStep, leg.playing]
    expect(state(), 'precondition').toEqual([0, 2, 1, true])

    p.deliver({ kind: 'asm-load', target: 'arm64', state: 'failed' })
    p.legs.retry('arm64')
    expect(p.posts()).toEqual([`ensure ${ARM64} at 1`])
    expect(p.session.legs.get(X86)).toBe(leg)
    expect(state()).toEqual([0, 2, 1, true])
  })

  it('retry asks for one target’s runs where both targets’ loads failed', () => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'asm', ARM64],
    ])
    p.start()
    for (const target of ['x86-64', 'arm64'] as const) p.deliver({ kind: 'asm-load', target, state: 'failed' })
    p.legs.retry('arm64')
    expect(p.posts()).toEqual([`ensure ${ARM64} at 1`])
    p.legs.retry('x86-64')
    expect(p.posts()).toEqual([`ensure ${X86} at 1`])
  })

  it('retry posts nothing for a package with no failed leg, while a compile is awaited, or with no program', () => {
    const p = page([['a', 'clif', CLIF]])
    p.legs.retry('clif')
    p.start()
    p.deliver(failed)
    p.legs.retry('x86-64')
    p.edit()
    p.legs.retry('clif')
    p.post()
    p.deliver(noSessionReply(p.client.gen))
    p.legs.retry('clif')
    expect(p.posts()).toEqual([])
  })

  it('a load that comes in later brings the clif run whose own load failed', () => {
    const p = page([
      ['a', 'clif', CLIF],
      ['b', 'clif', CLIF],
    ])
    p.start()
    p.deliver(failed)
    p.choose('b', CLIF_SPEED)
    expect(p.posts()).toEqual([`ensure ${CLIF_SPEED} at 0`])
    p.deliver({ kind: 'clif-load', state: 'loading' })
    p.deliver(ready)
    expect(p.posts(), 'and not the one it came in for').toEqual([`ensure ${CLIF} at 1`])
    p.deliver(ready)
    expect(p.posts(), 'at the next pass').toEqual([])
    p.whole(CLIF)
    expect(p.session.leg(CLIF).hist.length).toBe(1)
  })

  it('a load of a target that comes in later brings its run whose own load failed', () => {
    const p = page([
      ['a', 'asm', X86],
      ['b', 'asm', X86],
    ])
    p.start()
    p.deliver({ kind: 'asm-load', target: 'x86-64', state: 'failed' })
    p.choose('b', X86_2)
    p.posts()
    p.deliver({ kind: 'asm-load', target: 'arm64', state: 'ready' })
    expect(p.posts()).toEqual([])
    p.deliver({ kind: 'asm-load', target: 'x86-64', state: 'ready' })
    expect(p.posts()).toEqual([`ensure ${X86} at 1`])
  })

  it('a load that comes in asks nothing for a leg whose listing is on its way, nor while a compile is awaited', () => {
    const p = page([['a', 'clif', CLIF]])
    p.start()
    p.deliver(ready)
    expect(p.posts(), 'still blank, and not failed').toEqual([])
    p.deliver(failed)
    p.edit()
    p.deliver(ready)
    expect(p.posts(), 'the compile carries it').toEqual([])
    p.post()
    p.compiled()
    p.deliver(ready)
    expect(p.posts()).toEqual([])
  })

  it('a clif run asked for again says it has not run, not that it is at step 0', () => {
    const p = page([['a', 'clif', CLIF]])
    p.start()
    p.deliver(failed)
    p.legs.retry('clif')
    expect(p.stepText('a')).toBe('not run')
  })
})

describe('what a view says of a run asked for again', () => {
  it('a clif run dropped and asked for again says it records from step 0', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.park('a', true)
    p.park('a', false)
    expect(p.stepText('a')).toBe('step 0 …')
    p.edit()
    expect(p.stepText('a'), 'and still does while an edit compiles').toBe('step 0 — recompiling')
  })

  it('one shown again while an edit compiles says that too, until the answer', () => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.park('a', true)
    p.edit()
    p.post()
    p.posts()
    p.park('a', false)
    expect(p.stepText('a')).toBe('step 0 — recompiling')
    expect(p.posts(), 'nothing is asked for meanwhile').toEqual([])
    p.compiled()
    expect(p.posts()).toEqual([`ensure ${CLIF} at 0`])
    expect(p.stepText('a')).toBe('')
  })

  it.each([
    ['clif', CLIF],
    ['asm', X86],
  ] as const)('the %s run that could not go on says why again as soon as its view is back', (kind, key) => {
    const p = page([['a', kind, key]])
    p.start()
    p.listing(key, 'the stepper threw')
    p.park('a', true)
    p.park('a', false)
    expect(p.stepText('a')).toBe('the stepper threw')
    p.park('a', true)
    p.edit()
    p.post()
    p.park('a', false)
    expect(p.stepText('a'), 'while an edit compiles').toBe('the stepper threw')
    p.compiled()
    expect(p.stepText('a'), 'and not of the program compiled').toBe('')
  })

  it('a view waits for the answer of a run that could not go on before', () => {
    const p = page([['a', 'clif', CLIF]])
    p.start()
    p.listing(CLIF, 'the stepper threw')
    p.choose('a', CLIF_SPEED)
    p.whole(CLIF_SPEED)
    expect(p.keyOfView('a'), 'precondition').toBe(CLIF_SPEED)
    p.choose('a', CLIF)
    expect(p.keyOfView('a'), 'before the answer').toBe(CLIF_SPEED)
    p.listing(CLIF, 'the stepper threw')
    expect(p.keyOfView('a')).toBe(CLIF)
  })

  it.each([
    ['its run', CLIF],
    ['the listing chosen since', CLIF_SPEED],
  ])('a clif view back before %s has a step of the program compiled says that it recompiles', (_, key) => {
    const p = page([['a', 'clif', CLIF]])
    p.run()
    p.edit()
    p.post()
    p.compiled()
    p.choose('a', key)
    p.park('a', true)
    p.park('a', false)
    expect([p.keyOfView('a'), p.stepText('a')]).toEqual([key, 'step 0 — recompiling'])
    p.whole(key)
    expect(p.stepText('a')).toBe('step 0 of 0')
  })

  it('an asm run first asked for since the compile says that it is on its way, once its listing is up', () => {
    const p = page([['a', 'rxm', RXM]])
    p.run()
    p.open('b', 'asm', X86)
    expect(p.stepText('b')).toBe('')
    p.listing(X86)
    expect(p.stepText('b')).toBe('step 0 …')
  })

  /** As it said for the run left, whatever a run of its key said before. */
  it.each([
    ['of x86-64 at step 0', X86, ARM64, 'step 0 …'],
    ['of arm64, which has no steps', ARM64, X86, ''],
  ])('an asm view that leaves a run %s says so of the one chosen until that has a listing', (_, from, to, said) => {
    /** A page whose asm view shows `from` and is to go to `to`. */
    const leaving = () => {
      const p = page([['a', 'asm', X86]])
      p.run()
      p.result({ [X86]: 201 })
      if (from !== X86) {
        p.choose('a', from)
        p.whole(from)
      }
      expect(p.keyOfView('a'), 'precondition').toBe(from)
      p.choose('a', to)
      return p
    }
    const failing = leaving()
    expect(failing.entries(), 'precondition').toEqual(from === X86 ? ['asm 42 · 201 instructions'] : [])
    failing.deliver({ kind: 'asm-load', target: asmTargetOfKey(to) as 'arm64', state: 'failed' })
    expect([failing.keyOfView('a'), failing.stepText('a')], 'its package not loading').toEqual([to, said])
    expect(failing.entries(), 'nor does the results line keep the entry of the run left').toEqual([])

    const back = leaving()
    back.park('a', true)
    back.park('a', false)
    expect([back.keyOfView('a'), back.stepText('a')], 'taken off the page and put back').toEqual([to, said])
  })
})
