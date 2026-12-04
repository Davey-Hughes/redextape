import type { EditorView } from '@codemirror/view'
import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { chooseEncoding, controlName, frame, pressable, SHELL, tmStepText, until, watch } from './harness'

/** The hidden-recording spec's example: under `binary` its TM run stops at the 5,000,000-step cap, far past this case. */
const EXAMPLE = 'let mut n = 100000; while n > 0 { n = n - 1; } n'

const TO_END = 'to the end'
const STOP_HERE = 'stop here'

/** A step the run passes before the case stops it: past its first fill. */
const PAST = 100_000

/** `step-focus-recording.test.ts`'s stage: each `until` waits for this many steps at most, the run's whole wait in stages. */
const STAGE = 37_000

let view: EditorView

const newest = () => document.querySelector('[data-leaf="tm-0"] .controls button.to-newest') as HTMLButtonElement

/** The step the TM line shows: its first number, whatever form the line takes. */
const step = (): number => Number(/[\d,]+/.exec(tmStepText())?.[0]?.replaceAll(',', ''))

/**
 * **`⏭` RUNS TO THE END, AND ITS SECOND PRESS STOPS THE RUN WHERE IT GOT TO** (hidden-recording spec §4.1, §7, Q5,
 * Q-b), by real gestures on the TM view of the spec's example: named `to the end` before and after, `stop here` and
 * waiting while it runs, with the focus on it throughout. The run is stopped while the other legs may still record, so
 * nothing waits for the program's result first.
 */
describe('⏭ to the end, and pressed again', () => {
  beforeAll(async () => {
    document.body.innerHTML = SHELL
    view = await (await import('../../src/main')).ready
  })

  it('runs the TM leg past its first fill, named stop here with the focus, and Enter stops it where it got to', async () => {
    await chooseEncoding('binary')
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: EXAMPLE } })
    // THE PLAY BUTTON, LIVE ONCE THE RING HOLDS A SECOND STEP: the line reads the same from the build on.
    const play = document.querySelector('[data-leaf="tm-0"] .controls button[aria-label="play"]') as HTMLButtonElement
    // THIS PROGRAM'S FIRST CHUNK, NOT THE RUN SHOWN WHILE IT COMPILES: `play` is live on a leg holding two steps,
    // recompiling or not, and the page's own program can reach the TM view while the encoding is chosen above.
    await until(() => pressable(play) && !tmStepText().includes('recompiling'), 'the TM leg’s first chunk')
    const b = newest()
    expect({ name: controlName(b), live: pressable(b) }, 'precondition: ⏭ before the click').toEqual({
      name: TO_END,
      live: true,
    })

    await userEvent.click(b)
    const focus = watch(() => (document.activeElement === b ? 'on ⏭' : controlName(document.activeElement)))
    expect(
      { name: controlName(b), title: b.title, waiting: b.ariaDisabled === 'true', disabled: b.disabled },
      '⏭ while it runs',
    ).toEqual({ name: STOP_HERE, title: STOP_HERE, waiting: true, disabled: false })
    for (let from = step(); step() <= PAST; from = step())
      await until(() => step() > PAST || step() >= from + STAGE, `the run past step ${from}`)

    await userEvent.keyboard('{Enter}')
    expect({ name: controlName(b), live: pressable(b) }, '⏭ once stopped').toEqual({ name: TO_END, live: true })
    const stopped = step()
    await frame()
    expect(step(), 'the step shown a frame after the stop').toBe(stopped)
    expect(focus(), 'what held the focus from the click on').toEqual(['on ⏭'])
  }, 90_000)
})
