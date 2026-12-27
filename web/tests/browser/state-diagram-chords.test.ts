import { afterEach, describe, expect, it } from 'vitest'
import { TmPane } from '../../src/tm-pane'
import { DEFAULT_TM_DISPLAY, type TmDisplay } from '../../src/workspace'
import { COMPILED, tmFrame } from '../node/tm-machines'
import { CHORDS, controlState, frames, inertEvents } from './harness'

/** The state diagram's own keys, the arrows between its runtime boxes and between its local level's states, under a chord. */

/** `COMPILED`'s view, its diagram at `level`, in `mv0s1.c`, a state with neighbours on both sides. */
async function diagramAt(level: TmDisplay['level']): Promise<HTMLElement> {
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'tm'
  host.style.cssText = 'width: 900px; height: 900px'
  document.body.append(host)
  const pane = new TmPane(host, inertEvents(), {}, { ...DEFAULT_TM_DISPLAY, level })
  pane.setProgram(COMPILED, ['r0'])
  pane.render(tmFrame(8, 1, '_'), controlState(true, 'step 1'))
  await frames()
  return host
}

const press = (init: KeyboardEventInit): boolean => {
  const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init })
  document.activeElement?.dispatchEvent(e)
  return e.defaultPrevented
}

afterEach(() => {
  document.body.innerHTML = ''
})

describe.each(CHORDS)('with $held held', ({ init }) => {
  it('leaves an arrow on a runtime box to the browser', async () => {
    const host = await diagramAt('program')
    const [first, second] = host.querySelectorAll<HTMLElement>('.program-box')
    first?.focus()
    for (const key of ['ArrowDown', 'ArrowUp']) expect(press({ key, ...init }), `${key} is not taken`).toBe(false)
    expect(document.activeElement).toBe(first)
    expect(press({ key: 'ArrowDown' }), 'precondition: the arrow alone is the box’s').toBe(true)
    expect(document.activeElement).toBe(second)
  })

  it('leaves an arrow on a state of the local level to the browser', async () => {
    const host = await diagramAt('local')
    const at = host.querySelector<HTMLElement>('.local-node[tabindex="0"]')
    at?.focus()
    expect(document.activeElement, 'precondition: a state has the focus').toBe(at)
    for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']) {
      expect(press({ key, ...init }), `${key} is not taken`).toBe(false)
    }
    expect(document.activeElement).toBe(at)
    expect(press({ key: 'ArrowRight' }), 'precondition: the arrow alone is the level’s').toBe(true)
    expect(document.activeElement).not.toBe(at)
  })
})
