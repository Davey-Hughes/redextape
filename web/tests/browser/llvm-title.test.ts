import { beforeAll, describe, expect, it } from 'vitest'
import { userEvent } from 'vitest/browser'
import { bindingKey } from '../../src/view-header'
import { host, hosts, leafKind, mountAt, pickBinding, splitSame, titleOf, titleText, toggle, until } from './harness'

/**
 * **AN `llvm` VIEW IS A KIND OF ITS OWN THAT DRAWS THE RXM LEG** (LLVM IR view design §6, *The pane*; §9): its title
 * reads `llvm · program`, its title's menu offers an `llvm` pair beside the rxm one and marks its own current, and a
 * pick between the two kinds of one leg rebuilds the view as the kind picked, in either direction. **A VIEW BUILT
 * AFTER THE MODULE CAME LISTS IT**, from a pick or a split: the store asks once a generation and tells the views on
 * the page as the answer comes, so only the seed a new view is built with can give it the module. Not from the toggle,
 * which brings back the view it parked, its module with it.
 *
 * **THE PAIRS ARE READ AS THE MENU'S ITEMS**, by `bindingKey`, the key a pick names, and the one marked current by its
 * `aria-current`, which is what a reader is told of it.
 */

/** Whether `el` lists a module: a row of it drawn. */
const lists = (el: HTMLElement | null | undefined): boolean => el?.querySelector('.clif-row') != null

/** The hosts of the llvm views on the page. */
const llvmHosts = (): HTMLElement[] => hosts().filter((el) => el.dataset.kind === 'llvm')

/** A wait for the first module, which loads `pkg-llvm` and waits for the run's `result`. */
const MODULE_MS = 20_000

/**
 * The `⋯` menu's pairs for a split of the view `leaf`, as their `bindingKey`s, and the one it offers as *another view
 * of this*: the menu opened on a row split, read and closed.
 */
function splitPairs(leaf: string): { readonly same: string | undefined; readonly offered: string[] } {
  const more = host(leaf)?.querySelector<HTMLButtonElement>('button.view-more')
  if (more == null) throw new Error(`no view menu on [data-leaf="${leaf}"]`)
  more.click()
  const menu = document.getElementById(more.getAttribute('aria-controls') ?? '')
  menu?.querySelector<HTMLButtonElement>('button.view-split[data-dir="row"]')?.click()
  const pairs = [...(menu?.querySelectorAll<HTMLButtonElement>('.view-menu-pairs button') ?? [])]
  const same = pairs.find((b) => b.hasAttribute('data-same'))?.dataset.binding
  menu?.hidePopover()
  return { same, offered: pairs.map((b) => b.dataset.binding ?? '') }
}

/** The title menu's items of the view `leaf`, as `[key, text, current]`: the menu opened, read and closed. */
function offered(leaf: string): [string, string, boolean][] {
  const title = titleOf(leaf)
  if (title === null) throw new Error(`no title-selector on [data-leaf="${leaf}"]`)
  title.click()
  const menu = document.getElementById(title.getAttribute('aria-controls') ?? '')
  const items = [...(menu?.querySelectorAll<HTMLButtonElement>('button') ?? [])].map((b): [string, string, boolean] => [
    b.dataset.binding ?? '',
    b.textContent ?? '',
    b.hasAttribute('aria-current'),
  ])
  menu?.hidePopover()
  return items
}

beforeAll(async () => {
  await mountAt(1280, 896)
  await userEvent.click(toggle('llvm'))
  await until(() => host('llvm-0') !== null, 'the llvm toggle to show an llvm view')
}, 30_000)

describe('an llvm view’s title', () => {
  it('reads llvm · program, and its menu offers the llvm pair beside the rxm one, its own marked current', () => {
    expect(leafKind('llvm-0')).toBe('llvm')
    expect(titleText('llvm-0')).toBe('llvm · program')
    const items = offered('llvm-0')
    expect(items.map(([key]) => key)).toContain(bindingKey('rxm', 'source'))
    expect(items.filter(([, , current]) => current)).toEqual([[bindingKey('llvm', 'source'), 'llvm · program', true]])
    // THE KINDS IN THE ORDER THE APP LISTS THEM, `llvm` LAST: after the legs whose pairs it follows.
    expect(items.at(-1)?.[0]).toBe(bindingKey('llvm', 'source'))
  })

  it('offers another view of this in its ⋯ menu as the llvm pair, the rxm one beside it', () => {
    const { same, offered } = splitPairs('llvm-0')
    expect(same).toBe(bindingKey('llvm', 'source'))
    expect(offered).toContain(bindingKey('rxm', 'source'))
  })

  it('makes an rxm view of the llvm view when rxm · program is picked, and an llvm view again from there', async () => {
    await until(() => lists(host('llvm-0')), 'the llvm view to list the module before the picks', MODULE_MS)
    pickBinding('llvm-0', bindingKey('rxm', 'source'))
    await until(() => leafKind('llvm-0') === 'rxm', 'the pick to make the view an rxm view')
    expect(titleText('llvm-0')).toBe('rxm · program')
    expect(offered('llvm-0').filter(([, , current]) => current)).toEqual([
      [bindingKey('rxm', 'source'), 'rxm · program', true],
    ])

    pickBinding('llvm-0', bindingKey('llvm', 'source'))
    await until(() => leafKind('llvm-0') === 'llvm', 'the pick to make the view an llvm view')
    expect(titleText('llvm-0')).toBe('llvm · program')
    await until(() => lists(host('llvm-0')), 'the llvm view the pick built to list the module')
  }, 30_000)

  it('lists the module it already has in the llvm view a split makes of it', async () => {
    await until(() => lists(host('llvm-0')), 'the llvm view to list the module before the split', MODULE_MS)
    const before = new Set(llvmHosts())
    splitSame('llvm-0', 'row')
    await until(() => llvmHosts().length === 2, 'the split to make a second llvm view')
    const made = llvmHosts().find((el) => !before.has(el))
    await until(() => lists(made), 'the llvm view the split made to list the module')
  }, 30_000)
})
