import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it, onTestFinished, vi } from 'vitest'
import { HEADER_ORDER, KIND_WORD } from '../../src/layout'
import { inlineViewToggles } from '../../src/view-toggle-markup'
import { holdTimers, SHELL, until, type Walk, walkInParts } from '../browser/harness'

describe('SHELL', () => {
  it('carries the elements the app mounts into', () => {
    for (const sel of [
      '#appearance',
      '#workspace',
      '#reset-preset',
      '#examples',
      '#examples-menu',
      '#share',
      '#share-menu',
      '#settings',
      '#style',
      '#palette',
      '#notice',
      '#live',
      '#results',
      '#link-status',
      '#step-bar',
      '#views',
      '#inspector',
      '#appearance-choice',
      '#workspace-menu',
      '#settings-menu',
    ]) {
      // `id="…"`, NOT THE BARE WORD: a substring test is satisfied by a NEIGHBOUR's id — `#share` by
      // `id="share-menu"`, `#settings` by `id="settings-menu"`, `#appearance` by the settings label's
      // own text — so deleting the element this list is about would leave it green.
      expect(SHELL).toContain(`id="${sel.slice(1)}"`)
    }
    // `<main>` HOLDS TWO CHILDREN: the layout tree's own root and the inspector column beside it
    // (spec §9). `renderLayout` opens with `root.replaceChildren()`, so the tree needs a root of its
    // own while anything else lives in `<main>`.
    expect(SHELL).toContain('<div id="views"></div>')
  })
})

describe('the header', () => {
  /**
   * **THE ENCODING IS CHOSEN IN A TM VIEW'S `⋯` MENU, NOT IN THE HEADER** (the 6a spec's §4.5 note of 2026-11-30):
   * the page holds no element a second place to choose it could hang from, and `SHELL` is the page's markup.
   */
  it('carries no encoding select', () => {
    expect(SHELL).not.toContain('id="encoding"')
    expect(SHELL).not.toContain('class="encoding"')
  })
})

/**
 * THE GATE THAT HOLDS THE REAL PAGE AND THE TEST SHELL TOGETHER.
 *
 * **THE ID LIST ABOVE IS NOT ONE.** It reads `SHELL` and never opens `index.html`, so the two could
 * diverge completely, and the browser tier mounts `SHELL` and could not see it either: a mount point
 * deleted from `index.html` would leave that list and the browser tier green while `main()` threw `the
 * page is missing a mount point` on the real site.
 *
 * **STRUCTURE, NOT SUBSTRINGS.** `main.ts` also resolves `footer.strip` by CLASS, and `#inspector` has
 * to sit INSIDE `<main>` beside `#views` or the inspector column has nothing to be a column of — neither
 * fact is visible to a list of `id="…"` fragments. Comparing the whole body is the only form that holds
 * what the app actually depends on, and it costs one assertion.
 *
 * The module script is the one deliberate difference: `SHELL` is injected into a page that imports
 * `main.ts` itself, so it must not carry a second copy.
 */
describe('SHELL against index.html', () => {
  const html = inlineViewToggles(readFileSync(fileURLToPath(new URL('../../index.html', import.meta.url)), 'utf8'))

  /** Markup with every run of whitespace between tags collapsed, so indentation is not a difference. */
  const shape = (markup: string): string =>
    markup
      .replace(/<script type="module"[^>]*><\/script>/g, '')
      .replace(/>\s+</g, '><')
      .replace(/\s+/g, ' ')
      .trim()

  it('is the same markup the real page ships, from <header> to the end of the strip', () => {
    const body = /<body>([\s\S]*?)<\/body>/.exec(html)?.[1]
    expect(body, 'index.html has no <body> to compare against').toBeDefined()
    expect(shape(SHELL)).toBe(shape(body as string))
  })

  /**
   * **THE `views` TOGGLES ARE HELD TO A TEMPLATE WRITTEN OUT HERE.** `SHELL` and the page both take their buttons from
   * `viewToggleButtons`, so the case above cannot see a wrong button, and `app-header.ts`'s `viewToggles` adopts them
   * by these attributes.
   */
  it('ships the views toggles in the header’s order, each named by its kind’s word and not pressed', () => {
    const group = /<div id="views-shown"[^>]*>([\s\S]*?)<\/div>/.exec(html)?.[1] ?? ''
    const toggles = [...group.matchAll(/<button ([^>]*)>([^<]*)<\/button>/g)].map(([, attributes, word]) => [
      attributes,
      word,
    ])
    expect(toggles).toEqual(
      HEADER_ORDER.map((kind) => [
        `type="button" class="view-toggle" data-shows="${kind}" aria-pressed="false"`,
        KIND_WORD[kind],
      ]),
    )
  })
})

describe('until', () => {
  it('evaluates the predicate before its first sleep', async () => {
    let polls = 0
    await until(() => {
      polls += 1
      return true
    })
    expect(polls).toBe(1)
  })

  it('polls until the predicate flips', async () => {
    let n = 0
    await until(() => ++n > 3, 'four evaluations', 1_000, 1)
    expect(n).toBe(4)
  })

  /**
   * **A STATE THAT ARRIVED DURING A SLEEP OUTLASTING THE DEADLINE RESOLVES THE WAIT** — `until`'s doc: after every
   * sleep the predicate is read before the deadline is checked. A held main thread makes that sleep seconds long in
   * the browser tier; here the poll interval is simply longer than the timeout, and the state arrives within it.
   */
  it('resolves on a state that arrived during a sleep that outlasted the deadline', async () => {
    let arrived = false
    setTimeout(() => {
      arrived = true
    }, 5)
    await expect(until(() => arrived, 'the state', 20, 60)).resolves.toBeUndefined()
  })

  it('names the condition the call site described', async () => {
    await expect(until(() => false, 'the pane to mount', 30, 5)).rejects.toThrow(
      'timed out after 30ms waiting for the pane to mount',
    )
  })

  it('quotes the predicate source when the call site named nothing', async () => {
    await expect(until(() => 1 > 2, undefined, 30, 5)).rejects.toThrow(/waiting for `.*1 > 2.*`/)
  })

  it('truncates a predicate source too long to belong in a failure log', async () => {
    // Use a long inline string so toString() exceeds MAX_SOURCE_CHARS (120)
    const predicate = () =>
      'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'
        .length < 0
    await expect(until(predicate, undefined, 30, 5)).rejects.toThrow(/…`$/)
  })
})

describe('holdTimers', () => {
  it('fires each timer held but those the page cleared, whatever else it clears', () => {
    vi.stubGlobal('window', globalThis)
    onTestFinished(() => {
      vi.unstubAllGlobals()
    })
    const [kept, cleared] = [vi.fn(), vi.fn()]
    const fire = holdTimers(40)
    let timers = { held: 0, fired: 0 }
    try {
      window.setTimeout(kept, 40)
      window.clearTimeout(window.setTimeout(cleared, 40))
      // What CodeMirror's hover clears when it has no timer.
      window.clearTimeout(-1)
      window.clearTimeout(undefined)
    } finally {
      timers = fire()
    }
    expect(timers).toEqual({ held: 2, fired: 1 })
    expect([kept.mock.calls.length, cleared.mock.calls.length]).toEqual([1, 0])
  })
})

describe('walkInParts', () => {
  /**
   * A machine that arrives at step `end`, whose forward works until `stuckAt` and does nothing from there: what a
   * part's own check is for.
   */
  const machine = (end: number, stuckAt = Number.POSITIVE_INFINITY) => {
    let step = 0
    let restarts = 0
    let clicks = 0
    const walk: Walk = {
      to: 'inside cmpeq',
      restart: () => {
        step = 0
        restarts += 1
      },
      forward: () => {
        clicks += 1
        if (step < stuckAt) step += 1
      },
      arrived: () => step >= end,
      step: () => step,
    }
    return { walk, at: () => step, restarts: () => restarts, clicks: () => clicks }
  }

  it('walks each share in its own part and the rest in the last, and ends where one loop did', async () => {
    const m = machine(1732)
    const parts = walkInParts(m.walk, [578, 578])
    expect(parts).toHaveLength(3)
    const at: number[] = []
    for (const part of parts) {
      await part()
      at.push(m.at())
    }
    expect(at).toEqual([578, 1156, 1732])
    expect(m.clicks()).toBe(1732)
    expect(m.restarts()).toBe(1)
  })

  it('stops clicking once the walk has arrived, in whichever part that is', async () => {
    const m = machine(600)
    const at: number[] = []
    for (const part of walkInParts(m.walk, [578, 578])) {
      await part()
      at.push(m.at())
    }
    expect(at).toEqual([578, 600, 600])
    expect(m.clicks()).toBe(600)
  })

  it('starts where the machine is when the walk has no restart', async () => {
    const m = machine(40)
    for (let i = 0; i < 10; i += 1) m.walk.forward()
    const { restart: _, ...onward } = m.walk
    for (const part of walkInParts(onward, [20])) await part()
    expect(m.at()).toBe(40)
    expect(m.restarts()).toBe(0)
  })

  it('fails in the part whose clicks did nothing, by its number and with its figures', async () => {
    const m = machine(1732, 578)
    const parts = walkInParts(m.walk, [578, 578])
    await parts[0]?.()
    await expect(parts[1]?.()).rejects.toThrow(
      'part 2 of 3 of the walk to inside cmpeq clicked forward 578 times from step 578, and the machine is at step 578',
    )
  })

  it('fails in a part that clicked nothing short of the walk’s end', async () => {
    const m = machine(1732)
    const parts = walkInParts(m.walk, [578, 0])
    await parts[0]?.()
    await expect(parts[1]?.()).rejects.toThrow(
      'part 2 of 3 of the walk to inside cmpeq clicked nothing at step 578, short of it',
    )
  })
})
