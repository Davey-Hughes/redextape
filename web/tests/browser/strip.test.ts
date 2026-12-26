import type { EditorView } from '@codemirror/view'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import {
  controlIn,
  dblClickAt,
  frames,
  host,
  linkAt,
  linkStatus,
  liveText,
  rect,
  results,
  resultsText,
  SHELL,
  segments,
  sourceLinked,
  toggle,
  until,
} from './harness'
import { lambdaSettled } from './lambda-text'

/**
 * THE STRIP (Plan 7 part 2 spec §9) — the readout and the link sentence on one line, the readout showing the
 * program's value and counts.
 */

const PROGRAM = 'let x: Nat = 40; x + 2'
let view: EditorView

const state = () => document.querySelector<HTMLElement>('#results')?.dataset.state

/**
 * The λ view on its newest step, step 7, with that step's tree drawn. **THE LINK GESTURES BELOW NEED IT TO HAVE A
 * SENTENCE TO SAY**: `x` has no node in step 7's λ term, which the line says, and step 0's term, where a run opens
 * (`History`), still holds it, which leaves the line empty.
 */
async function lambdaAtNewest(): Promise<void> {
  document.querySelector<HTMLButtonElement>('[data-leaf="lambda-0"] .controls button.to-newest')?.click()
  await until(() => document.querySelector('[data-leaf="lambda-0"] .step')?.textContent === 'step 7 of 7', 'step 7')
  await lambdaSettled()
}

beforeAll(async () => {
  document.body.innerHTML = SHELL
  view = await (await import('../../src/main')).ready
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: PROGRAM } })
  await until(() => state() === 'idle' && resultsText().startsWith('λ 42'), 'the first compile')
  await lambdaAtNewest()
})

// **`show` TAKES A THUNK PAIR** (`readout.ts`'s `Lines`): the strip and the inspector draw different shapes
// from the same frame, and handing over both eagerly would pay for the unused one on every playback frame.
// These cases are about the strip, so `rows` is never called.
const strip = (texts: readonly string[]) => ({
  segments: () => texts.map((text) => ({ text, title: text })),
  rows: () => [],
})

describe('the strip', () => {
  it("reads the program's value and counts in one line, without the normal form", () => {
    const [lambda, rxm, tm, ...rest] = segments()
    expect(lambda).toBe('λ 42 · 7 reductions')
    expect(rxm).toBe('rxm 42 · 5 instructions')
    expect(tm).toMatch(/^TM 42 · 2,870 transitions · width \d+$/)
    expect(rest).toEqual([])
    expect(document.querySelector('.strip #results + #link-status')).not.toBeNull()
  })

  it('announces the link sentence after a link gesture, and shows no notice for it', () => {
    view.dispatch({ selection: { anchor: PROGRAM.indexOf('x + 2') } })
    view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: "'", ctrlKey: true, cancelable: true }))
    expect(linkStatus()).not.toBe('')
    expect(liveText().trimEnd()).toBe(linkStatus())
    expect(document.querySelector<HTMLElement>('#notice')?.hidden).toBe(true)
  })

  /**
   * **THE SAME GESTURE, AFTER AN EDIT, IS STILL A CHANGE** — spec §11, and the accessibility item this
   * announcement closes. A keystroke rewrites the line twice without announcing either state ("linking
   * resumes when this compiles", then empty when the compile lands), so a second click on the same
   * construct is the line changing from nothing to a sentence. A memo of the last sentence ANNOUNCED
   * cannot see that: `link-wiring.ts` compares the line before and after instead.
   */
  it('announces it again after an edit, though the sentence is the same one', async () => {
    const said = liveText().trimEnd()
    expect(said).not.toBe('')

    view.dispatch({ changes: { from: view.state.doc.length, insert: ' ' } })
    await until(() => state() === 'idle', 'the recompile')
    await lambdaAtNewest()

    // THE RAW TEXT, NOT THE TRIMMED ONE: the live region already held this sentence from the gesture in
    // the test above, so "it says the same words" is true whether or not anything was announced. What
    // says it was announced AGAIN is that the region's text changed at all — `notice.ts`'s `say` toggles
    // a trailing space precisely so a repeated sentence is a change a screen reader reads out.
    const raw = liveText()
    view.dispatch({ selection: { anchor: PROGRAM.indexOf('x + 2') } })
    view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: "'", ctrlKey: true, cancelable: true }))
    expect(linkStatus()).toBe(said)
    expect(liveText()).not.toBe(raw)
    expect(liveText().trimEnd()).toBe(said)
  })
})

const stripBar = () => document.querySelector('.strip-bar') as HTMLElement
const sentence = () => document.querySelector('#link-status') as HTMLElement
const opened = () => results().getAttribute('aria-expanded')
/** The boxes of the page but for what the bar draws: the strip's own row, the views' root and each view. */
const pageBoxes = () =>
  [...document.querySelectorAll('header, main, #views, #views [data-leaf], .strip')].map((el) => {
    const { left, top, width, height } = rect(el)
    return [el.id || el.getAttribute('data-leaf') || el.className, left, top, width, height].join(' ')
  })
/** Where the words in `el` are drawn. */
const words = (el: Element): DOMRect[] => {
  const range = document.createRange()
  range.selectNodeContents(el)
  return [...range.getClientRects()].filter((r) => r.width > 0)
}

describe('the strip’s one row', () => {
  beforeAll(async () => {
    if (host('rxm-0') === null) toggle('rxm')?.click()
    await until(() => host('rxm-0') !== null, 'the rxm view')
  })
  beforeEach(async () => {
    if (opened() === 'true') results().click()
    await page.viewport(1280, 800)
    return () => page.viewport(1280, 800)
  })

  /**
   * At widths where the line leaves the sentence its room, part of it, and almost none. Open, the bar keeps a row for
   * the sentence, so its own text holds still too where the sentence takes one row, as it does but in a narrow window.
   */
  it.each([
    [1280, 'closed'],
    [1280, 'open'],
    [800, 'closed'],
    [800, 'open'],
    [390, 'closed'],
    [390, 'open'],
  ])(
    'moves nothing as a run reaches the pin, as another is made and as it clears, %i px wide and %s',
    async (width, as) => {
      await page.viewport(width, 800)
      if (as === 'open') results().click()
      await frames()
      const boxes = new Set<string>()
      const said = new Set<string>()
      const read = () => {
        boxes.add([...pageBoxes(), as === 'open' && width === 390 ? '' : rect(stripBar()).top].join('; '))
        said.add(linkStatus())
        const line = rect(results())
        for (const r of words(sentence())) {
          expect(r.bottom, `${linkStatus()}: inside the strip`).toBeLessThanOrEqual(rect(stripBar()).bottom)
          if (as === 'closed') expect(rect(sentence()).left, 'clear of the line').toBeGreaterThan(line.right)
          else expect(r.top, 'under the line').toBeGreaterThanOrEqual(line.bottom)
        }
      }
      linkAt(view, PROGRAM.indexOf('x + 2'))
      for (const leaf of ['rxm-0', 'lambda-0']) {
        const press = (label: string) => controlIn(host(leaf) as HTMLElement, label)?.click()
        press('↺')
        await frames()
        read()
        for (let step = 0; step < 7; step += 1) {
          press('▶')
          if (leaf === 'lambda-0') await lambdaSettled()
          read()
        }
      }
      for (const other of ['let', '40', '2']) {
        linkAt(view, PROGRAM.indexOf(other))
        read()
      }
      // ESCAPE IS THE EDITOR'S OWN WHILE THE FOCUS IS IN IT (`link-clear.ts`'s `escapeClears`).
      ;(document.activeElement as HTMLElement | null)?.blur()
      await userEvent.keyboard('{Escape}')
      expect(sourceLinked(), 'precondition: the pin cleared').toBeNull()
      read()
      const all = [...said].join(' | ')
      expect(all, 'precondition: the rxm run reached the pin').toContain('the rxm run is here right now')
      expect(all, 'precondition: the λ term lost it').toContain('no node in the λ term')
      expect(said, 'precondition: and the line was blank').toContain('')
      expect([...boxes]).toHaveLength(1)
    },
  )

  it('cuts its line at the end for the sentence, and gives the whole of it back', async () => {
    await page.viewport(800, 800)
    await frames()
    const cut = () => results().scrollWidth > results().clientWidth
    expect(cut(), 'precondition: the line fits with no sentence').toBe(false)
    linkAt(view, PROGRAM.indexOf('let'))
    await frames()
    expect(linkStatus(), 'precondition: a sentence').not.toBe('')
    expect(cut()).toBe(true)
    expect(getComputedStyle(results()).textOverflow).toBe('ellipsis')
    expect(sentence().title, 'the sentence’s tooltip').toBe(linkStatus())
    ;(document.activeElement as HTMLElement | null)?.blur()
    await userEvent.keyboard('{Escape}')
    expect(linkStatus(), 'precondition: the sentence gone').toBe('')
    expect(cut()).toBe(false)
  })

  /** At a phone's width, where the closed bar cuts the line whatever is pinned. Each press at one point of the strip. */
  it.each(['the line', 'the sentence', 'the space after them'])(
    'opens over the page at a click on %s, and closes at another there',
    async (where) => {
      await page.viewport(where === 'the space after them' ? 1280 : 390, 800)
      if (where === 'the sentence') linkAt(view, PROGRAM.indexOf('let'))
      await frames()
      const row = rect(document.querySelector('.strip'))
      const target = where === 'the line' ? rect(results()) : where === 'the sentence' ? rect(sentence()) : row
      const x = where === 'the space after them' ? row.right - 40 : (target.left + target.right) / 2
      const press = () => userEvent.click(document.body, { position: { x, y: row.bottom - 8 } })
      const before = pageBoxes()
      expect(opened()).toBe('false')
      await press()
      expect(opened()).toBe('true')
      expect(pageBoxes(), 'nothing under the bar moves').toEqual(before)
      expect(rect(stripBar()).top, 'the bar grew upwards').toBeLessThan(row.top)
      expect(rect(stripBar()).bottom).toBe(row.bottom)
      const box = rect(results())
      expect(sentence().scrollWidth, 'the sentence, whole').toBeLessThanOrEqual(sentence().clientWidth)
      expect(rect(sentence()).bottom, 'the sentence, whole').toBeLessThanOrEqual(rect(stripBar()).bottom)
      for (const r of words(results())) {
        expect(r.right, 'every word, whole').toBeLessThanOrEqual(box.right + 0.5)
        expect(r.bottom, 'every word, whole').toBeLessThanOrEqual(box.bottom + 0.5)
      }
      const top = document.elementFromPoint(box.left + 4, box.top + 4)
      expect(results().contains(top), 'the bar is over the views').toBe(true)
      await press()
      expect(opened()).toBe('false')
      expect(rect(stripBar()).top).toBe(row.top)
    },
  )

  it('opens over whatever the views draw at their foot, the editor’s Tab hint among it', async () => {
    // Ctrl+M KEEPS THE HINT UP UNTIL THE NEXT, with the focus elsewhere too, and CodeMirror draws it in a layer of its own.
    const hint = () => document.querySelector('.cm-tab-hint')
    // THE SOURCE VIEW DOWN TO THE STRIP, with the view under it off the page.
    toggle('rxm').click()
    view.focus()
    await userEvent.keyboard('{Control>}m{/Control}')
    await until(() => hint() !== null, 'the hint')
    try {
      await frames()
      const foot = rect(document.querySelector('.strip')).top
      expect(rect(hint()).bottom, 'precondition: at the foot').toBeGreaterThan(foot - 12)
      results().click()
      const bar = rect(stripBar())
      const over: string[] = []
      for (let x = 4; x < bar.right; x += 8)
        for (let y = bar.top + 2; y < foot; y += 4) {
          const el = document.elementFromPoint(x, y)
          if (!stripBar().contains(el)) over.push(`${el?.className} at ${x}, ${y}`)
        }
      expect(over).toEqual([])
    } finally {
      view.focus()
      await userEvent.keyboard('{Control>}m{/Control}')
      await until(() => hint() === null, 'the hint to go')
      toggle('rxm').click()
    }
  })

  it('opens and closes by Enter and Space, on the line as a button', async () => {
    results().focus()
    expect(document.activeElement, 'the line takes the focus').toBe(results())
    expect(results()).toHaveAttribute('role', 'button')
    const states: (string | null)[] = []
    for (const key of ['{Enter}', '{Enter}', ' ', ' ']) {
      await userEvent.keyboard(key)
      states.push(opened())
    }
    expect(states).toEqual(['true', 'false', 'true', 'false'])
  })

  it('takes every click of a double-click and the click after it, and a click on text a drag selected', async () => {
    const row = rect(results())
    const at = { x: row.left + 30, y: (row.top + row.bottom) / 2 }
    // A COPY EACH TIME: vitest scales the position it is given, in place.
    const click = () => userEvent.click(document.body, { position: { ...at } })
    await dblClickAt(at)
    expect(opened(), 'opened and closed').toBe('false')
    await click()
    expect(opened(), 'the click after a double-click').toBe('true')
    await click()
    expect(opened()).toBe('false')
    await userEvent.dragAndDrop(results(), results(), {
      sourcePosition: { x: 4, y: row.height / 2 },
      targetPosition: { x: 200, y: row.height / 2 },
    })
    expect(getSelection()?.toString(), 'precondition: the drag selected some of the line').toContain('42')
    expect(opened(), 'a drag opens nothing').toBe('false')
    await click()
    expect(opened(), 'a click on the selected text').toBe('true')
  })

  it.each([
    ['touch', 'true'],
    ['mouse', 'false'],
  ])('a press that slips 10 px and still ends in a click, by %s: opens is %s', (pointerType, want) => {
    const { left, top } = rect(results())
    const at = (slip: number) => ({ bubbles: true, clientX: left + 20 + slip, clientY: top + 5 })
    const pointer = { pointerId: 7, isPrimary: true, pointerType }
    results().dispatchEvent(new PointerEvent('pointerdown', { ...at(0), ...pointer }))
    results().dispatchEvent(new PointerEvent('pointermove', { ...at(10), ...pointer }))
    results().dispatchEvent(new MouseEvent('click', { ...at(10), detail: 1 }))
    expect(opened()).toBe(want)
  })

  it('answers a screen reader’s click, which comes with no press', () => {
    results().click()
    expect(opened()).toBe('true')
    expect(results()).toHaveAccessibleDescription('shows the whole line')
  })

  it('keeps a double-click that closes it off the view under it, for that moment alone', async () => {
    await page.viewport(390, 800)
    await frames()
    results().click()
    const bar = rect(stripBar())
    const at = { x: bar.left + 40, y: bar.top + 8 }
    const heard: string[] = []
    const hear = (e: Event) => heard.push(e.type)
    const views = document.querySelector('#views') as HTMLElement
    for (const type of ['mousedown', 'click', 'dblclick']) views.addEventListener(type, hear)
    try {
      await dblClickAt(at)
      expect(opened()).toBe('false')
      expect(heard, 'what the views heard of it').toEqual([])
      const under = (across = 0) => document.elementFromPoint(at.x + across, at.y)
      expect(views.contains(under()), 'precondition: the place still held').toBe(false)
      expect(views.contains(under(60)), 'the view beside it, meanwhile').toBe(true)
      await until(() => views.contains(under()), 'the place to be the view’s again')
    } finally {
      for (const type of ['mousedown', 'click', 'dblclick']) views.removeEventListener(type, hear)
    }
  })

  it('closes on Escape wherever it was clicked, which leaves the pin to the next Escape', async () => {
    linkAt(view, PROGRAM.indexOf('x + 2'))
    const row = rect(document.querySelector('.strip'))
    await userEvent.click(document.body, { position: { x: row.right - 40, y: row.bottom - 8 } })
    expect(opened(), 'precondition: open').toBe('true')
    await userEvent.keyboard('{Escape}')
    expect(opened()).toBe('false')
    results().dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', repeat: true, bubbles: true, cancelable: true }),
    )
    expect(sourceLinked(), 'the pin, through the same press held down').not.toBeNull()
    await userEvent.keyboard('{Escape}')
    expect(sourceLinked()).toBeNull()
  })

  it('leaves a click that closes a menu to the menu', async () => {
    await userEvent.click(document.querySelector('#examples') as HTMLElement)
    const menu = () => document.querySelector(':popover-open')
    expect(menu(), 'precondition: a menu open').not.toBeNull()
    await userEvent.click(results())
    expect(menu()).toBeNull()
    expect(opened()).toBe('false')
  })

  it('opens under the view keys’ hint', async () => {
    results().focus()
    await userEvent.keyboard('{Enter}')
    await userEvent.keyboard('{Control>}.{/Control}')
    const hint = document.querySelector('#view-keys') as HTMLElement
    await until(() => !hint.hidden, 'the hint')
    // IT TAKES NO POINTER, and `elementFromPoint` passes over what takes none.
    hint.style.pointerEvents = 'auto'
    try {
      const [box, bar] = [rect(hint), rect(stripBar())]
      expect(box.bottom, 'precondition: the two overlap').toBeGreaterThan(bar.top)
      expect(hint.contains(document.elementFromPoint((box.left + box.right) / 2, box.bottom - 4))).toBe(true)
    } finally {
      hint.style.pointerEvents = ''
      await userEvent.keyboard('{Escape}')
    }
  })

  it('reads as words with a space between one leg and the next', () => {
    expect(resultsText()).toBe(segments().join(' '))
  })
})

/**
 * **`createReadout` ON ITS OWN ELEMENT.** The tests above drive the strip through the whole app, which is
 * the right way to check what it reads; it cannot reach the first call of a readout's
 * life, because by the time a test can look, the app has already made it. These build their own host and
 * call `show` directly.
 */
describe('createReadout', () => {
  it('says what it describes on the very first call, whose strip is empty', async () => {
    const { createReadout } = await import('../../src/readout')
    const host = document.createElement('div')
    // THE APP'S OWN FIRST CALL: no program yet, nothing to say.
    createReadout(host).show(null, strip([]), [])
    expect(host.dataset.describes, 'the first call wrote no data-describes').toBe('none')
  })

  it('describes a program error as the program after a call that had no program', async () => {
    const { createReadout } = await import('../../src/readout')
    const host = document.createElement('div')
    const readout = createReadout(host)
    readout.show(null, strip([]), [])
    expect(host.dataset.describes).toBe('none')
    // An error arm that returned before writing the attribute would let `'none'` survive into a program error, and a
    // recompile under that error would not dim it.
    readout.show({ kind: 'error', error: 'the worker stopped' } as never, strip([]), [])
    expect(host.dataset.describes, 'a program error still read as describing nothing').toBe('program')
  })

  /**
   * **THE DIM IS A RUNNING COMPILE'S, AND ONLY WHILE THE LINE DESCRIBES A PROGRAM** (`style.css`'s `.results` rule): a
   * readout with no program yet, as on the run's first frames, has nothing a compile could make stale, so it keeps its
   * full opacity while the compile runs. The element carries the class the stylesheet keys on, and the browser tier's
   * setup file loads the app's own stylesheet for every file.
   */
  it('dims for a running compile only while it describes a program', async () => {
    const { createReadout } = await import('../../src/readout')
    const host = document.createElement('section')
    host.className = 'results'
    host.dataset.state = 'running'
    document.body.append(host)
    try {
      const readout = createReadout(host)
      readout.show(null, strip([]), [])
      expect(host.dataset.describes).toBe('none')
      expect(getComputedStyle(host).opacity, 'a line with no program, dimmed for the compile').toBe('1')
      readout.show({ kind: 'error', error: 'the worker stopped' } as never, strip([]), [])
      expect(getComputedStyle(host).opacity, 'a program line under a running compile, not dimmed').toBe('0.55')
    } finally {
      host.remove()
    }
  })

  it('is a button only while it draws the strip’s line', async () => {
    const { createReadout } = await import('../../src/readout')
    const bar = document.createElement('div')
    bar.className = 'strip-bar'
    bar.style.width = '300px'
    const host = document.createElement('div')
    host.className = 'results'
    bar.append(host)
    document.body.append(bar)
    try {
      const readout = createReadout(host, bar)
      const button = () => [
        host.getAttribute('role'),
        host.getAttribute('aria-expanded'),
        host.getAttribute('tabindex'),
      ]
      readout.show(null, strip([]), [])
      expect(button(), 'with nothing to say').toEqual([null, null, null])
      readout.show(null, strip(['λ 42 · 7 reductions']), [])
      expect(button()).toEqual(['button', 'false', '0'])
      readout.show({ kind: 'error', error: 'the worker stopped' } as never, strip([]), [])
      expect(button(), 'under a worker error').toEqual([null, null, null])
      const banner = host.querySelector('.banner') as HTMLElement
      expect(banner.scrollWidth, 'the error, read whole').toBeLessThanOrEqual(banner.clientWidth)
      expect(host.scrollWidth, 'the error, read whole').toBeLessThanOrEqual(host.clientWidth)
      readout.setMode('inspector')
      readout.show(null, { segments: () => [], rows: () => [{ label: 'λ value', value: '42' }] }, [])
      expect(button(), 'in the inspector').toEqual([null, null, null])
      bar.click()
      expect(button(), 'nor does a click make it one').toEqual([null, null, null])
    } finally {
      bar.remove()
    }
  })

  /**
   * Spec §9: "the full text of anything it truncates is in its `title`". The stylesheet ellipsises a
   * segment that does not fit, so the untruncated text has to live somewhere the pointer can reach — and
   * on the SEGMENT rather than on `#results`, where it would describe the button the line is.
   */
  it('carries each segment’s whole text in its own title', async () => {
    const { createReadout } = await import('../../src/readout')
    const host = document.createElement('div')
    const long = `λ ${'9'.repeat(200)} · 1 reduction`
    createReadout(host).show(null, strip([long, 'TM 42 · 3 transitions · width 8']), [])
    const segs = [...host.querySelectorAll<HTMLElement>('.segment')]
    expect(segs.map((s) => s.title)).toEqual([long, 'TM 42 · 3 transitions · width 8'])
    expect(segs.map((s) => s.textContent)).toEqual([long, 'TM 42 · 3 transitions · width 8'])
    expect(host.title, 'the strip itself must not get a name from its contents').toBe('')
  })
})
