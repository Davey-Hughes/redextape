import type { EditorView } from '@codemirror/view'
import { computeAccessibleName } from 'dom-accessibility-api'
import { afterEach, beforeAll, describe, expect, it } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import type { LanguageId } from '../../src/lsp-protocol'
import { example, mount, pickExample, redo, runsTo, undo } from './examples-fixture'
import { chooseOption, clickWorkspaceItem, frames, rect, sourcePane, text, undoButton, until } from './harness'

/**
 * **THE SOURCE VIEW'S HEADER SAYS WHICH LANGUAGE THE PROGRAM IS IN, AND SO DOES THE EDITOR'S NAME**: a program of one's
 * own reads as nothing but errors to a person who takes it for another language. It is a label beside the title, and
 * the view is called `source` wherever it is named. ONE MOUNT FOR THE FILE BUT FOR THE RELOAD, for the reason
 * `app.test.ts` gives.
 */

const SAID: Readonly<Record<LanguageId, { readonly title: string; readonly editor: string }>> = {
  redextape: { title: 'source', editor: 'source program editor' },
  redextape_c: { title: 'source · rxC', editor: 'source program editor, rxC' },
  redextape_ml: { title: 'source · rxML', editor: 'source program editor, rxML' },
}

let view: EditorView

const heading = () => sourcePane().querySelector('h2') as HTMLElement
const said = () => ({ title: heading().textContent, editor: computeAccessibleName(view.contentDOM) })
/** The language's name in the header, or `null` where it says none. */
const name = () => sourcePane().querySelector<HTMLElement>('.view-title-language > span')

beforeAll(async () => {
  await page.viewport(1280, 800)
  view = await mount()
}, 30_000)

describe('the language beside the source view’s title', () => {
  it('follows a pick and the editor’s undo and redo of it, and redextape is not named', async () => {
    expect(said(), 'the program the page opens on').toEqual(SAID.redextape)
    await pickExample('fact', 'redextape_c')
    expect(said()).toEqual(SAID.redextape_c)
    await pickExample('sum-to', 'redextape_ml')
    expect(said()).toEqual(SAID.redextape_ml)
    view.focus()
    await undo()
    expect(said()).toEqual(SAID.redextape_c)
    await undo()
    expect(said()).toEqual(SAID.redextape)
    await redo()
    expect(said()).toEqual(SAID.redextape_c)
  })

  it('follows a pick’s own undo', async () => {
    await pickExample('fact')
    await pickExample('fact', 'redextape_ml')
    await userEvent.click(undoButton() as HTMLButtonElement)
    expect(text(view)).toBe(example('fact').text)
    expect(said()).toEqual(SAID.redextape)
  })

  it('is there after a reload', async () => {
    await pickExample('fact', 'redextape_c')
    await runsTo('24')
    view = await mount()
    expect(text(view)).toBe(example('fact', 'redextape_c').text)
    expect(said()).toEqual(SAID.redextape_c)
  })

  /** **`source` IS THE VIEW'S NAME**, and the language is the program's: the toggle and the Stage's tab name the view. */
  it('is in no other name of the view', async () => {
    await pickExample('fact', 'redextape_c')
    expect(document.querySelector('#views-shown [data-shows="source"]')?.textContent).toBe('source')
    clickWorkspaceItem('[data-preset="stage"]')
    try {
      const tab = () => document.querySelector('[role="tab"][data-leaf="source"]')
      await until(() => tab() !== null, 'the Stage’s tabs')
      expect(tab()?.textContent).toBe('source')
    } finally {
      clickWorkspaceItem('[data-preset="explorer"]')
    }
  })
})

/**
 * **NAMING A LANGUAGE MOVES NOTHING IN THE HEADER**: its height, and where the title and each control are, are
 * redextape's in every language, in the view as laid out and at the 160 px a split leaves one. The name gives way,
 * cut on its one line.
 */
describe('the source view’s header', () => {
  afterEach(async () => {
    sourcePane().style.maxWidth = ''
    await page.viewport(1280, 800)
  })

  it.each([
    [1280, 800],
    [1024, 768],
    [360, 640],
  ])('is laid out the same in every language at %i × %i', async (width, height) => {
    await page.viewport(width, height)
    for (const floor of ['', '160px']) {
      sourcePane().style.maxWidth = floor
      const laidOut: Record<string, unknown> = {}
      for (const language of ['redextape', 'redextape_c', 'redextape_ml'] as const) {
        await pickExample('fact', language)
        await frames()
        const header = sourcePane().querySelector('.view-header') as HTMLElement
        const controls = [...header.querySelectorAll<HTMLElement>('.view-title, button.view-more, button.view-close')]
        expect(controls, 'precondition: the title and both controls').toHaveLength(3)
        laidOut[language] = [header, ...controls].map((el) => Object.values(rect(el).toJSON()))
        if (language === 'redextape') continue
        const box = rect(name())
        const actions = rect(header.querySelector('.view-actions'))
        expect(box.height, `${language}: one line`).toBeLessThan(
          2 * Number.parseFloat(getComputedStyle(header).fontSize),
        )
        const beside = actions.top < box.bottom ? actions.left : rect(header).right
        expect(box.right, `${language}: clear of the controls`).toBeLessThanOrEqual(beside)
      }
      expect(laidOut.redextape_c, `rxC ${floor}`).toEqual(laidOut.redextape)
      expect(laidOut.redextape_ml, `rxML ${floor}`).toEqual(laidOut.redextape)
    }
  })

  it('has the name whole in its tooltip where it is cut', async () => {
    await pickExample('fact', 'redextape_ml')
    sourcePane().style.maxWidth = '160px'
    await frames()
    const el = name() as HTMLElement
    expect(el.scrollWidth, 'precondition: the name is cut').toBeGreaterThan(el.clientWidth)
    expect(getComputedStyle(el).textOverflow).toBe('ellipsis')
    expect(el.title).toBe(SAID.redextape_ml.title)
  })

  /** Read with `innerText`, which applies the uppercase a style gives its headings: `RXC` is no name of the language. */
  it.each(['instrument', 'paper', 'terminal'])(
    'draws the name in its own case, dimmer than the title, in %s',
    async (style) => {
      await pickExample('fact', 'redextape_c')
      chooseOption('#style', style)
      await until(() => document.documentElement.dataset.style === style, `the style ${style}`)
      await frames()
      // biome-ignore lint/performance/useDomNodeTextContent: only innerText applies the heading's text-transform
      expect(name()?.innerText.trim()).toBe('· rxC')
      const colour = (el: Element | null) => getComputedStyle(el as Element).color
      expect(colour(name())).toBe(colour(heading()))
      expect(colour(name())).not.toBe(colour(sourcePane().querySelector('.view-title')))
    },
  )
})
