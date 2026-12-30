import { afterEach, describe, expect, it } from 'vitest'
import { LEG_NAME } from '../../src/legs'
import { MENU_ORDER, type ViewKind } from '../../src/panes'
import { sourceViewHeader, viewHeader } from '../../src/view-header'

afterEach(() => {
  document.body.replaceChildren()
})

const mount = (kind: ViewKind, onPick: (k: ViewKind) => void = () => undefined) => {
  const h = viewHeader(kind, onPick)
  document.body.append(h.el)
  return h
}

describe('the title-selector', () => {
  it('names its kind, in the header heading, and is a button that discloses a menu', () => {
    const h = mount('lambda')
    const title = h.el.querySelector<HTMLButtonElement>('h2 > button.view-title')
    expect(title?.textContent).toBe('λ')
    expect(title?.dataset.binding).toBe('lambda')
    expect(title?.hasAttribute('aria-haspopup')).toBe(false)
    expect(title?.getAttribute('aria-expanded')).toBe('false')
  })

  it('opens a menu of every kind, its own marked, and reports a pick', () => {
    const picks: ViewKind[] = []
    const h = mount('lambda', (k) => picks.push(k))
    h.el.querySelector<HTMLButtonElement>('button.view-title')?.click()
    const items = [...document.querySelectorAll<HTMLButtonElement>('.view-title-menu button')]
    expect(items.map((b) => b.textContent)).toEqual(MENU_ORDER.map((k) => LEG_NAME[k]))
    expect(items.map((b) => b.dataset.binding)).toEqual([...MENU_ORDER])
    expect(items.filter((b) => b.getAttribute('aria-current') === 'true').map((b) => b.dataset.binding)).toEqual([
      'lambda',
    ])
    expect(document.activeElement).toBe(items[0])
    items.find((b) => b.dataset.binding === 'tm')?.click()
    expect(picks).toEqual(['tm'])
  })

  it('closes on a pick of its own kind, giving the focus back to the title', () => {
    const picks: ViewKind[] = []
    const h = mount('tm', (k) => picks.push(k))
    const title = h.el.querySelector<HTMLButtonElement>('button.view-title')
    title?.focus()
    title?.click()
    const menu = document.querySelector('.view-title-menu')
    expect(menu?.matches(':popover-open')).toBe(true)
    document.querySelector<HTMLButtonElement>('.view-title-menu button[aria-current="true"]')?.click()
    expect(menu?.matches(':popover-open')).toBe(false)
    expect(document.activeElement).toBe(title)
    expect(picks).toEqual(['tm'])
  })
})

describe('the source view header', () => {
  it('is titled "source", as plain text', () => {
    const s = sourceViewHeader()
    expect(s.el.querySelector('h2 span.view-title')?.textContent).toBe('source')
    expect(s.el.querySelector('button.view-title')).toBeNull()
  })
})
