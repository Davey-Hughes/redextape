import { afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init from '../../../pkg/redextape_wasm.js'
import { contrastRatio } from '../../src/contrast'
import { type FlagsPort, flagsBox } from '../../src/flags-box'
import { keepFocusOn } from '../../src/focus-handoff'
import { wireLinkClear } from '../../src/link-clear'
import { PALETTE_IDS } from '../../src/palettes'
import { applySkin, STYLE_IDS } from '../../src/skin'
import { createStripToggle } from '../../src/strip-toggle'
import { type FlagKind, parseLine, refusal, takes } from '../../src/view-flags'
import { viewHeader } from '../../src/view-header'
import { chromiumOnly } from './engine'
import { frames, rect } from './harness'

/**
 * THE FLAGS BOX, in a view's header made here: the box alone, with a speed select beside it and a panel below, and no
 * app. What a line means is `view-flags.test.ts`'s.
 */

/** A view of `kind` at `line`, and every line its box has applied. */
function mount(kind: FlagKind, line: string, over: { style?: string; port?: Partial<FlagsPort> } = {}) {
  const applied: string[] = []
  const force = { line }
  const pane = document.createElement('section')
  pane.className = 'pane'
  pane.dataset.kind = kind
  pane.style.cssText = `position: absolute; top: 40px; left: 40px; width: 640px; ${over.style ?? ''}`
  const header = viewHeader(kind, () => undefined)
  const controls = document.createElement('div')
  controls.className = 'controls'
  const speed = document.createElement('select')
  speed.className = 'speed'
  speed.add(new Option('1×'))
  controls.append(speed)
  header.steps.append(controls)
  const box = flagsBox({
    kind,
    current: () => force.line,
    apply: (next) => {
      applied.push(next)
      force.line = next
    },
    ...over.port,
  })
  header.actions.append(box.el)
  const panel = document.createElement('div')
  panel.tabIndex = 0
  panel.textContent = 'the panel below'
  panel.style.height = '200px'
  pane.append(header.el, panel)
  document.body.append(pane)
  const input = box.el.querySelector('input') as HTMLInputElement
  const message = box.el.querySelector('[popover]') as HTMLElement
  return { applied, force, pane, header: header.el, actions: header.actions, speed, panel, box, input, message }
}
type Mounted = ReturnType<typeof mount>

const shown = (m: Mounted): boolean => m.message.matches(':popover-open')

/** The tooltip of a box whose view of `kind` is at `line`. */
const tooltip = (kind: FlagKind, line: string): string => (line === '' ? takes(kind) : `${line}\n\n${takes(kind)}`)

/** Type `text` over what the box holds, as a user does. */
async function typeOver(m: Mounted, text: string): Promise<void> {
  await userEvent.click(m.input)
  await userEvent.keyboard('{Control>}a{/Control}{Delete}')
  if (text !== '') await userEvent.keyboard(text)
  expect(m.input.value, 'precondition: the entry is in the box').toBe(text)
}

/** Why a view of `kind` refuses `line`, which it must. */
const why = (kind: FlagKind, line: string): string => {
  const parsed = parseLine(kind, line)
  if (parsed.ok) throw new Error(`a view of ${kind} takes ${line}`)
  return refusal(kind, parsed)
}

/** Each Escape the page hears from here on: whether something had used it. */
function hearEscapes(): boolean[] {
  const heard: boolean[] = []
  const hear = (e: KeyboardEvent) => {
    if (e.key === 'Escape') heard.push(e.defaultPrevented)
  }
  document.addEventListener('keydown', hear)
  stops.push(() => document.removeEventListener('keydown', hear))
  return heard
}

const stops: (() => void)[] = []

beforeAll(async () => {
  await init()
})

beforeEach(async () => {
  await page.viewport(1280, 800)
})

afterEach(() => {
  for (const stop of stops.splice(0)) stop()
  document.body.replaceChildren()
})

describe('the flags box', () => {
  it('shows the line in force, is named in words, and says that line and what its view takes', async () => {
    const m = mount('tm', '--encoding symbolic')
    expect(m.input.value).toBe('--encoding symbolic')
    expect(m.input.placeholder).toBe('flags')
    expect(await page.getByRole('textbox', { name: 'compile flags', exact: true }).elements()).toEqual([m.input])
    expect(m.input.title).toBe(tooltip('tm', '--encoding symbolic'))
    expect(shown(m)).toBe(false)
  })

  it('says only what its view takes where the line in force is empty', async () => {
    const m = mount('rxm', '')
    expect(m.input.title).toBe(takes('rxm'))
    await typeOver(m, '-O2')
    await userEvent.keyboard('{Enter}')
    expect(m.input.title).toBe(tooltip('rxm', '-O2'))
    await typeOver(m, '')
    await userEvent.keyboard('{Enter}')
    expect(m.input.title).toBe(takes('rxm'))
  })

  it('says the line in force in its tooltip, and not an entry typed, pasted or refused', async () => {
    const m = mount('rxm', '-O1')
    await typeOver(m, '-O2')
    expect(m.input.title, 'typed').toBe(tooltip('rxm', '-O1'))
    m.force.line = '-O0'
    m.box.sync()
    expect(m.input.value, 'precondition: still being typed').toBe('-O2')
    expect(m.input.title, 'a line that comes into force meanwhile').toBe(tooltip('rxm', '-O0'))
    m.input.select()
    document.execCommand('insertText', false, '-O7')
    expect(m.input.value, 'precondition: pasted').toBe('-O7')
    expect(m.input.title, 'pasted').toBe(tooltip('rxm', '-O0'))
    await userEvent.keyboard('{Enter}')
    await userEvent.click(m.panel)
    expect(m.input.getAttribute('aria-invalid'), 'precondition: refused').toBe('true')
    expect(m.input.title, 'refused').toBe(tooltip('rxm', '-O0'))
    m.force.line = '-O2 --opt tco'
    m.box.sync()
    expect(m.input.title).toBe(tooltip('rxm', '-O2 --opt tco'))
  })

  it('has no tooltip over its message, though the view draws', async () => {
    const m = mount('rxm', '-O1')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    m.box.sync()
    expect(shown(m), 'precondition').toBe(true)
    expect(m.input.title).toBe('')
  })

  it('is described by what its view takes alone, its line being its value, and by its message while one is open', async () => {
    const m = mount('rxm', '-O1')
    /** A description has its white space collapsed. */
    const taken = takes('rxm').replace(/\s+/g, ' ')
    expect(m.input).toHaveAccessibleDescription(taken)
    await typeOver(m, '-O2')
    await userEvent.keyboard('{Enter}')
    expect(m.input).toHaveAccessibleDescription(taken)
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    expect(shown(m), 'precondition').toBe(true)
    expect(m.input).toHaveAccessibleDescription(why('rxm', '-O7'))
    await userEvent.keyboard('{Escape}')
    expect(m.input).toHaveAccessibleDescription(taken)
  })

  it('is as tall as the speed select, in its border and the mono font', () => {
    const m = mount('rxm', '')
    const [ours, speed] = [getComputedStyle(m.input), getComputedStyle(m.speed)]
    for (const property of [
      'font-family',
      'font-size',
      'border-top-width',
      'border-top-style',
      'border-top-color',
      'border-top-left-radius',
      'background-color',
    ]) {
      expect.soft(ours.getPropertyValue(property), property).toBe(speed.getPropertyValue(property))
    }
    expect(rect(m.input).height).toBeGreaterThan(0)
    expect(Math.abs(rect(m.input).height - rect(m.speed).height)).toBeLessThanOrEqual(0.5)
  })

  it('gives the actions that hold it a width of their own, and leaves the others as they are', () => {
    const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize)
    const bare = viewHeader('clif', () => undefined)
    document.body.append(bare.el)
    const read = (el: Element) => {
      const { flexGrow, flexShrink, flexBasis, maxWidth, flexWrap } = getComputedStyle(el)
      return { flexGrow, flexShrink, flexBasis, maxWidth, flexWrap }
    }
    expect(read(bare.actions)).toEqual({
      flexGrow: '0',
      flexShrink: '1',
      flexBasis: 'auto',
      maxWidth: 'none',
      flexWrap: 'wrap',
    })
    expect(read(mount('rxm', '').actions)).toEqual({
      flexGrow: '1',
      flexShrink: '1',
      flexBasis: `${6 * rem}px`,
      maxWidth: `${26 * rem}px`,
      flexWrap: 'nowrap',
    })
  })

  it('applies on Enter, once, with single spaces', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '  -O2   --no-opt  dce ')
    expect(m.applied, 'nothing on a keystroke').toEqual([])
    // THE ENTER THAT ENDS A COMPOSITION IS THE INPUT METHOD'S.
    m.input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true }))
    expect(m.applied).toEqual([])
    await userEvent.keyboard('{Enter}')
    expect(m.applied).toEqual(['-O2 --no-opt dce'])
    expect(m.input.value).toBe('-O2 --no-opt dce')
    await userEvent.keyboard('{Enter}')
    await userEvent.click(m.panel)
    expect(m.applied).toEqual(['-O2 --no-opt dce'])
  })

  it('applies when the focus leaves, once, with single spaces', async () => {
    const m = mount('rxm', '')
    await typeOver(m, ' -O1  --opt   tco')
    await userEvent.click(m.panel)
    expect(m.applied).toEqual(['-O1 --opt tco'])
    expect(m.input.value).toBe('-O1 --opt tco')
    await userEvent.click(m.input)
    await userEvent.click(m.panel)
    expect(m.applied).toEqual(['-O1 --opt tco'])
  })

  it('applies an empty line', async () => {
    const m = mount('tm', '--encoding unary')
    await typeOver(m, '')
    await userEvent.keyboard('{Enter}')
    expect(m.applied).toEqual([''])
  })

  it('does not apply the line in force again, and shows it as it is', async () => {
    const m = mount('rxm', '-O2 --no-opt dce')
    await typeOver(m, '-O2  --no-opt  dce ')
    await userEvent.keyboard('{Enter}')
    expect(m.applied).toEqual([])
    expect(m.input.value).toBe('-O2 --no-opt dce')
  })

  it('Escape puts the line in force back, and is prevented only while there is an entry to put back', async () => {
    const m = mount('rxm', '-O1')
    const escapes = hearEscapes()
    await typeOver(m, '-O2')
    await userEvent.keyboard('{Escape}')
    expect(m.input.value).toBe('-O1')
    expect(escapes).toEqual([true])
    await userEvent.keyboard('{Escape}')
    expect(escapes).toEqual([true, false])
    // A REFUSED ENTRY IS ONE TOO, and its message goes with it.
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    expect(shown(m)).toBe(true)
    await userEvent.keyboard('{Escape}')
    expect(m.input.value).toBe('-O1')
    expect(shown(m)).toBe(false)
    expect(m.input.hasAttribute('aria-invalid')).toBe(false)
    expect(escapes).toEqual([true, false, true])
    await userEvent.click(m.panel)
    expect(m.applied).toEqual([])
  })

  it('holds no entry once what was typed is the line in force again', async () => {
    const m = mount('rxm', '-O1')
    const escapes = hearEscapes()
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    expect(shown(m)).toBe(true)
    await userEvent.keyboard('{Backspace}1')
    expect(m.input.value, 'precondition: typed back').toBe('-O1')
    expect([shown(m), m.input.hasAttribute('aria-invalid')]).toEqual([false, false])
    await userEvent.keyboard('{Escape}')
    expect(escapes).toEqual([false])
    m.force.line = '-O2'
    m.box.sync()
    expect(m.input.value).toBe('-O2')
  })

  it('applies an entry the focus leaves, though the view draws before the box hears of it', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O2')
    m.panel.focus()
    m.box.sync()
    expect(m.input.value).toBe('-O2')
    await frames()
    expect(m.applied).toEqual(['-O2'])
  })

  // SAID BY HAND, as no test can take the focus from the window: the input is sent `focusout` and is still the active
  // element.
  it.each(['-O2', '-O7'])('leaves an entry of %s alone while the window has lost the focus', async (entry) => {
    const m = mount('rxm', '')
    await typeOver(m, entry)
    m.input.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    expect(document.activeElement).toBe(m.input)
    m.box.sync()
    await frames()
    m.box.sync()
    expect(m.applied).toEqual([])
    expect(shown(m)).toBe(false)
    expect(m.input.value).toBe(entry)
  })

  it('follows the line in force, but leaves an entry being typed alone', async () => {
    const m = mount('rxm', '-O1')
    m.force.line = '-O2'
    m.box.sync()
    expect(m.input.value).toBe('-O2')
    await typeOver(m, '-O0')
    m.force.line = '-O1'
    m.box.sync()
    expect(m.input.value).toBe('-O0')
  })

  it('shows the new line when the view syncs it while applying', async () => {
    const m: Mounted = mount('rxm', '', {
      port: {
        apply: (line) => {
          m.force.line = line
          m.box.sync()
          seen.push(m.input.value)
        },
      },
    })
    const seen: string[] = []
    await typeOver(m, '-O2  --opt tco')
    await userEvent.keyboard('{Enter}')
    expect(seen).toEqual(['-O2 --opt tco'])
  })
})

describe('a refused line', () => {
  it('changes nothing and moves nothing', async () => {
    const m = mount('rxm', '-O1')
    await typeOver(m, '--no-opt  live-frames')
    const boxes = () =>
      [m.header, ...m.header.querySelectorAll('*'), m.panel]
        .filter((el) => el !== m.message)
        .map((el) => JSON.stringify(rect(el)))
    const before = boxes()
    await userEvent.keyboard('{Enter}')
    expect(shown(m)).toBe(true)
    expect(m.message.textContent).toBe(why('rxm', '--no-opt live-frames'))
    await frames()
    expect(boxes()).toEqual(before)
    // KEPT AS TYPED, and marked, with why read out as the box's description.
    expect(m.input.value).toBe('--no-opt  live-frames')
    expect(m.input.getAttribute('aria-invalid')).toBe('true')
    expect(m.message.getAttribute('role')).toBe('alert')
    expect(m.input.getAttribute('aria-describedby')).toBe(m.message.id)
    expect(document.querySelectorAll(`#${m.message.id}`).length).toBe(1)
    expect(m.input.title, 'no tooltip over the message').toBe('')
    await userEvent.click(m.panel)
    expect(m.input.title).toBe(tooltip('rxm', '-O1'))
    expect(m.input.value).toBe('--no-opt  live-frames')
    expect(m.applied).toEqual([])
  })

  it('is described by its own box’s message', async () => {
    const [a, b] = [mount('rxm', ''), mount('rxm', '', { style: 'top: 320px' })]
    for (const [m, line] of [
      [a, '-O7'],
      [b, '--nope'],
    ] as const) {
      await typeOver(m, line)
      await userEvent.keyboard('{Enter}')
      const described = document.getElementById(m.input.getAttribute('aria-describedby') ?? '')
      expect(described).toBe(m.message)
      expect(described?.textContent).toBe(why('rxm', line))
    }
  })

  it('has its tooltip back when the page closes the message', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    expect(m.input.title).toBe('')
    m.message.hidePopover()
    await frames()
    expect(m.input.title).toBe(takes('rxm'))
  })

  it('loses its message at an Escape anywhere, stays marked, and has the message back with the focus', async () => {
    const m = mount('rxm', '')
    const escapes = hearEscapes()
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Tab}')
    expect([shown(m), document.activeElement === m.panel], 'precondition: said as the focus left').toEqual([true, true])
    await userEvent.keyboard('{Escape}')
    expect(shown(m)).toBe(false)
    expect(escapes, 'not used').toEqual([false])
    expect([m.input.value, m.input.getAttribute('aria-invalid')]).toEqual(['-O7', 'true'])
    m.input.focus()
    expect(shown(m), 'back').toBe(true)
    // ONE THE PAGE'S VIEW KEYS TAKE FOR THEMSELVES, on the window as the press comes in, is still an Escape.
    const swallow = (e: KeyboardEvent) => e.stopPropagation()
    window.addEventListener('keydown', swallow, true)
    stops.push(() => window.removeEventListener('keydown', swallow, true))
    m.panel.focus()
    expect(shown(m), 'precondition: still said').toBe(true)
    await userEvent.keyboard('{Escape}')
    expect(shown(m)).toBe(false)
  })

  it('has its message under the box, from the box’s start', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    const [box, message] = [rect(m.input), rect(m.message)]
    expect(message.width * message.height).toBeGreaterThan(0)
    expect(message.top).toBeGreaterThanOrEqual(box.bottom)
    expect(message.top - box.bottom).toBeLessThanOrEqual(8)
    expect(Math.abs(message.left - box.left)).toBeLessThanOrEqual(0.5)
  })

  it('loses its message as it is changed, and is applied once it is right', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    await userEvent.keyboard('{Backspace}')
    expect(shown(m)).toBe(false)
    expect(m.input.hasAttribute('aria-invalid')).toBe(false)
    expect(m.input.hasAttribute('aria-describedby')).toBe(false)
    await userEvent.keyboard('2{Enter}')
    expect(m.applied).toEqual(['-O2'])
    expect(shown(m)).toBe(false)
  })

  it.each(['Enter', 'the focus leaving'])(
    'refused on %s, the message goes at the next press elsewhere and comes back with the focus',
    async (on) => {
      const m = mount('rxm', '')
      await typeOver(m, '-O7')
      if (on === 'Enter') await userEvent.keyboard('{Enter}')
      else await userEvent.click(m.panel)
      expect(shown(m), 'said').toBe(true)
      await userEvent.click(m.message)
      expect(shown(m), 'a press on the message is not elsewhere').toBe(true)
      await userEvent.click(m.panel)
      expect(shown(m), 'gone').toBe(false)
      expect(m.input.value).toBe('-O7')
      await userEvent.click(m.input)
      expect(shown(m), 'back').toBe(true)
      expect(m.message.textContent).toBe(why('rxm', '-O7'))
      await userEvent.click(m.panel)
      expect(shown(m), 'gone again').toBe(false)
      expect(m.applied).toEqual([])
    },
  )

  it('is kept by a sync while the line in force stands, and gives way to a new one', async () => {
    const m = mount('rxm', '-O1')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    m.box.sync()
    expect(m.input.value).toBe('-O7')
    expect(shown(m)).toBe(true)
    m.force.line = '-O2'
    m.box.sync()
    expect(m.input.value).toBe('-O2')
    expect(shown(m)).toBe(false)
    expect(m.input.hasAttribute('aria-invalid')).toBe(false)
  })

  it.each([
    ['at the right edge of a 1280 px window', 1280, 'left: auto; right: 0'],
    ['at the bottom of the window', 1280, 'top: auto; bottom: -205px'],
    ['at the bottom right of the window', 1280, 'left: auto; right: 0; top: auto; bottom: -205px'],
    // OFF BOTH EDGES, so that a long message fits from neither end of the box.
    ['on a phone', 320, 'left: 30px; width: 250px'],
    ['at the bottom of a phone', 320, 'left: 30px; width: 250px; top: auto; bottom: -205px'],
  ])('keeps its message inside the window %s', async (_where, width, style) => {
    await page.viewport(width, 800)
    const m = mount('tm', '', { style })
    const gutter = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) / 4
    // THE LONGEST KIND OF MESSAGE, AND ONE WHOSE ONE WORD IS WIDER THAN THE MESSAGE MAY BE.
    for (const line of ['--opt everything', `--${'x'.repeat(200)}`]) {
      await typeOver(m, line)
      await userEvent.keyboard('{Enter}')
      expect(shown(m)).toBe(true)
      const [box, r] = [rect(m.input), rect(m.message)]
      expect(r.left, line).toBeGreaterThanOrEqual(gutter - 0.01)
      expect(r.right, line).toBeLessThanOrEqual(innerWidth - gutter + 0.01)
      expect(r.top, line).toBeGreaterThanOrEqual(gutter - 0.01)
      expect(r.bottom, line).toBeLessThanOrEqual(innerHeight - gutter + 0.01)
      expect(r.top >= box.bottom || r.bottom <= box.top, 'clear of the box').toBe(true)
      expect(r.left <= box.right && r.right >= box.left, 'above or below it').toBe(true)
      expect(m.message.scrollWidth, 'its text inside it').toBeLessThanOrEqual(m.message.clientWidth)
    }
  })

  it('takes the message with it when its view closes', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    expect(shown(m)).toBe(true)
    m.pane.remove()
    await frames()
    expect(document.querySelector(':popover-open')).toBeNull()
    expect(shown(m)).toBe(false)
    await userEvent.click(document.documentElement)
    expect(shown(m)).toBe(false)
  })

  it.each(['-O2', '-O7'])('drops an entry of %s not yet applied when its view closes', async (entry) => {
    const m = mount('rxm', '')
    await typeOver(m, entry)
    m.pane.remove()
    await frames()
    expect(m.applied).toEqual([])
    expect(document.querySelector(':popover-open')).toBeNull()
  })

  // AS `pane-host.ts`'s `keepingFocus` RUNS EVERY CHANGE OF THE LAYOUT: the focus is given back in the same call.
  it.each(['-O2', '--opt'])(
    'leaves an entry of %s alone while its view is moved with the focus in it',
    async (entry) => {
      const m = mount('rxm', '')
      await typeOver(m, entry)
      keepFocusOn(m.input, () => {
        m.pane.remove()
        m.box.sync()
        document.body.append(m.pane)
        m.box.sync()
      })
      m.input.focus()
      await frames()
      expect(document.activeElement).toBe(m.input)
      expect(m.applied).toEqual([])
      expect(shown(m)).toBe(false)
      expect(m.input.hasAttribute('aria-invalid')).toBe(false)
      expect(m.input.value).toBe(entry)
    },
  )

  /** Take `m`'s view off the page as one put away is, the focus going to another view, and bring it back. */
  const awayAndBack = async (m: Mounted, away: () => void = () => undefined): Promise<void> => {
    const other = mount('clif', '', { style: 'top: 320px' })
    m.pane.remove()
    other.panel.focus()
    await frames()
    away()
    document.body.append(m.pane)
    m.box.sync()
  }

  it.each(['-O2', '-O7'])('shows the line in force, not an entry of %s, when its view was put away', async (entry) => {
    const m = mount('rxm', '-O1')
    await typeOver(m, entry)
    await awayAndBack(m)
    expect(m.input.value).toBe('-O1')
    expect(m.applied).toEqual([])
    expect([shown(m), m.input.hasAttribute('aria-invalid')]).toEqual([false, false])
  })

  // IN FIREFOX THE NEXT `sync` DOES IT, which the case above has.
  it('drops the entry as its view is put away', async (ctx) => {
    chromiumOnly(ctx, 'Firefox sends no focusout for an element taken off the page')
    const m = mount('rxm', '-O1')
    await typeOver(m, '-O2')
    await awayAndBack(m, () => expect(m.input.value).toBe('-O1'))
  })

  it('is still marked when its view was put away', async () => {
    const m = mount('rxm', '-O1')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    await awayAndBack(m)
    expect([m.input.value, m.input.getAttribute('aria-invalid'), shown(m)]).toEqual(['-O7', 'true', false])
    m.input.focus()
    expect(shown(m)).toBe(true)
  })

  it('leaves the page’s own Escapes and presses to the page while its message is open', async () => {
    const m = mount('rxm', '')
    const views = document.createElement('div')
    document.body.append(views)
    views.append(m.pane)
    let cleared = 0
    wireLinkClear(views, { unpin: () => cleared++, gestures: () => 0 })
    const strip = document.createElement('div')
    const line = document.createElement('span')
    line.textContent = 'a line'
    strip.append(line)
    document.body.append(strip)
    createStripToggle(line, strip).offer(true)
    line.click()
    expect(line.getAttribute('aria-expanded'), 'precondition: the strip’s line is open').toBe('true')
    // ANOTHER MESSAGE, UP THROUGHOUT: the box takes its own down before the page's listeners hear the key or the press.
    const other = document.createElement('div')
    other.popover = 'manual'
    other.textContent = 'a message'
    other.style.inset = 'auto auto 0 0'
    document.body.append(other)
    other.showPopover()

    await typeOver(m, '-O7')
    await userEvent.keyboard('{Tab}')
    expect(shown(m), 'precondition: said as the focus left').toBe(true)
    expect(document.activeElement).toBe(m.panel)
    await userEvent.keyboard('{Escape}')
    expect(cleared, 'Escape in a view clears the link').toBe(1)
    m.input.focus()
    line.focus()
    expect(shown(m), 'precondition: said again').toBe(true)
    await userEvent.keyboard('{Escape}')
    expect(line.getAttribute('aria-expanded'), 'Escape on the strip’s line closes it').toBe('false')
    m.input.focus()
    await userEvent.click(m.panel)
    expect(shown(m)).toBe(false)
    expect(cleared, 'the press that puts the message away clears the link too').toBe(2)
  })

  it('leaves Escape to a menu that is open once the focus is out of the box', async () => {
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    const title = m.header.querySelector('button.view-title') as HTMLButtonElement
    title.focus()
    await userEvent.keyboard('{Enter}')
    const menu = m.header.querySelector('.view-title-menu') as HTMLElement
    expect(menu.matches(':popover-open') && shown(m), 'precondition: both are open').toBe(true)
    await userEvent.keyboard('{Escape}')
    expect(menu.matches(':popover-open')).toBe(false)
    expect(m.input.value).toBe('-O7')
  })
})

describe('its colours', () => {
  /** `rgb(r, g, b)` as `getComputedStyle` writes an opaque colour, as `#rrggbb`. */
  const hex = (rgb: string): string => {
    const channels = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(rgb)
    if (channels === null) throw new Error(`not an opaque rgb(): ${rgb}`)
    return `#${channels
      .slice(1)
      .map((c) => Number(c).toString(16).padStart(2, '0'))
      .join('')}`
  }

  it.each(STYLE_IDS)('can be read in every palette, light and dark, in %s', async (style) => {
    const root = document.documentElement
    const kept = ['style', 'data-style', 'data-theme'].map((name) => [name, root.getAttribute(name)] as const)
    stops.push(() => {
      for (const [name, value] of kept) {
        if (value === null) root.removeAttribute(name)
        else root.setAttribute(name, value)
      }
    })
    const m = mount('rxm', '')
    await typeOver(m, '-O7')
    await userEvent.keyboard('{Enter}')
    const probe = document.createElement('span')
    probe.style.color = 'var(--error)'
    document.body.append(probe)
    const seen = new Set<string>()
    for (const palette of PALETTE_IDS) {
      for (const theme of ['light', 'dark'] as const) {
        applySkin(root, style, palette, null)
        root.setAttribute('data-theme', theme)
        const where = `${palette}, ${theme}`
        const [message, input] = [getComputedStyle(m.message), getComputedStyle(m.input)]
        const error = getComputedStyle(probe).color
        expect(message.color, where).toBe(error)
        expect(message.borderTopColor, where).toBe(error)
        expect(input.borderTopColor, where).toBe(error)
        const ground = hex(message.backgroundColor)
        expect(contrastRatio(hex(message.color), ground), where).toBeGreaterThanOrEqual(4.5)
        const under = hex(getComputedStyle(document.body).backgroundColor)
        expect(contrastRatio(hex(input.color), under), where).toBeGreaterThanOrEqual(4.5)
        const placeholder = getComputedStyle(m.input, '::placeholder')
        expect(placeholder.opacity, where).toBe('1')
        expect(contrastRatio(hex(placeholder.color), under), where).toBeGreaterThanOrEqual(4.5)
        seen.add(`${ground} ${error}`)
      }
    }
    expect(seen.size, 'precondition: each palette was drawn').toBe(PALETTE_IDS.length * 2)
  })
})
