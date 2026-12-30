import { beforeAll, describe, expect, it } from 'vitest'
import init from '../../../pkg/redextape_wasm.js'
import { AsmPane } from '../../src/asm-pane'
import { ClifPane } from '../../src/clif-pane'
import type { FlagsPort } from '../../src/flags-box'
import { LambdaPane } from '../../src/lambda-pane'
import { LlvmPane } from '../../src/llvm-pane'
import { LLVM_COPY } from '../../src/llvm-view'
import { TmPane } from '../../src/tm-pane'
import type { FlagKind } from '../../src/view-flags'
import { hearLoops, inertEvents, menuOf, moreOf, newPaneHost } from './harness'

/**
 * WHERE A VIEW'S `⋯` MENU PARTS ITS CHECKBOXES FROM THE GROUP OF CHOICES OVER THEM, so that the first does not read as
 * one more choice of it: each view with a checkbox under a group, built by hand with a flags line as the app gives it.
 */

beforeAll(async () => {
  await init()
})

hearLoops(() => {
  document.body.innerHTML = ''
})

const flags = (kind: FlagKind): FlagsPort => ({ kind, current: () => '', apply: () => {} })

/** Each view, the class of its first checkbox and what builds it, with a flags line or none. */
const VIEWS = [
  ['λ', 'expand-all', (host: HTMLElement) => new LambdaPane(host, inertEvents())],
  ['TM', 'tapes-follow', (host: HTMLElement) => new TmPane(host, inertEvents({ flags: flags('tm') }))],
  ['clif', 'clif-compact', (host: HTMLElement) => new ClifPane(host, inertEvents({ flags: flags('clif') }))],
  ['llvm', 'llvm-step-setup', (host: HTMLElement) => new LlvmPane(host, inertEvents({ flags: flags('llvm') }))],
  ['asm', 'asm-bytes', (host: HTMLElement) => new AsmPane(host, inertEvents({ flags: flags('asm') }))],
] as const

/** The items of the open `⋯` menu of `host`, a divider as `—`, a group as its name and a button as its class. */
const drawn = (host: HTMLElement): string[] => {
  moreOf(host).click()
  const menu = menuOf(moreOf(host))
  expect(menu.matches(':popover-open'), 'precondition: the menu is open').toBe(true)
  return [...(menu.querySelector('.view-menu-main')?.children ?? [])].map((el) => {
    if (!el.matches('hr.view-menu-sep')) return el.getAttribute('aria-label') ?? el.className
    expect(getComputedStyle(el).borderTopStyle, 'a divider is a line').toBe('solid')
    return '—'
  })
}

describe('the ⋯ menu', () => {
  it.each(VIEWS)('of a view of %s has one line under its groups, over its first checkbox', (_, first, build) => {
    const host = newPaneHost()
    build(host)
    const label = host.querySelector(`button.${first}`)?.getAttribute('aria-label')
    const items = drawn(host)
    const at = items.indexOf('—')
    expect(items[at + 1]).toBe(label)
    expect(items.filter((i) => i === '—')).toHaveLength(1)
    const over = menuOf(moreOf(host)).querySelector('.view-menu-main')?.children[at - 1]
    expect(over?.classList.contains('view-menu-group'), 'under a group').toBe(true)
  })

  it('has none over a checkbox that nothing is over', () => {
    const host = newPaneHost()
    new LlvmPane(host, inertEvents())
    expect(drawn(host)).toEqual(['step through setup'])
    const moving = newPaneHost()
    const pane = new LlvmPane(moving, inertEvents({ splitRow: () => {}, splitColumn: () => {} }))
    pane.setLayoutControls(false, true, { sourceAvailable: false })
    expect(
      drawn(moving).filter((i) => i === '—'),
      'the layout’s own line alone',
    ).toHaveLength(1)
  })

  it('says what *step through setup* does in a tooltip and once to a screen reader', () => {
    const host = newPaneHost()
    new LlvmPane(host, inertEvents())
    moreOf(host).click()
    const item = host.querySelector('button.llvm-step-setup') as HTMLButtonElement
    expect(item.textContent, 'not said in the item too').toBe('step through setup')
    const says = (when: string) => {
      expect(item.title, when).toBe(LLVM_COPY.setup)
      expect(item, when).toHaveAccessibleName('step through setup')
      expect(item.getAttribute('aria-description'), when).toBe(LLVM_COPY.setup)
      expect(item, when).toHaveAccessibleDescription(LLVM_COPY.setup)
    }
    says('off')
    item.click()
    expect(item.getAttribute('aria-checked'), 'precondition: on').toBe('true')
    says('on')
  })
})
