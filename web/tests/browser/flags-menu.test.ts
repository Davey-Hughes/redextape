import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import init from '../../../pkg/redextape_wasm.js'
import { ASM_COPY } from '../../src/asm-view'
import { flagsBox } from '../../src/flags-box'
import { flagsMenu } from '../../src/flags-menu'
import { type FlagKind, isTooLong, parseLine } from '../../src/view-flags'
import { viewHeader, viewMenu } from '../../src/view-header'
import { centreOf, rect, until } from './harness'

/**
 * A VIEW'S FLAGS IN ITS `⋯` MENU, beside its flags box in a header made here, with no app. What a line means is
 * `view-flags.test.ts`'s, and the width box's own gestures are `field-width.test.ts`'s.
 */

/** A view of `kind` at `line`, its menu open, and every line applied. */
function mount(kind: FlagKind, line: string) {
  const applied: string[] = []
  const force = { line }
  const port = {
    kind,
    current: () => force.line,
    apply: (next: string) => {
      applied.push(next)
      force.line = next
    },
  }
  const pane = document.createElement('section')
  pane.className = 'pane'
  pane.style.cssText = 'position: absolute; top: 20px; left: 400px; width: 640px'
  const header = viewHeader(kind, () => undefined)
  const menu = viewMenu(header.actions, {})
  const box = flagsBox(port)
  const intent = vi.fn()
  const flags = flagsMenu(menu, port, box, intent)
  header.actions.prepend(box.el)
  pane.append(header.el)
  document.body.append(pane)
  const el = header.actions.querySelector('.view-menu') as HTMLElement
  ;(header.actions.querySelector('.view-more') as HTMLButtonElement).click()
  expect(el.matches(':popover-open'), 'precondition: the menu is open').toBe(true)
  const input = box.el.querySelector('input') as HTMLInputElement
  const message = box.el.querySelector('[popover]') as HTMLElement
  return { applied, force, menu: el, flags, input, message, intent }
}
type Mounted = ReturnType<typeof mount>

const groupsOf = (m: Mounted) => [...m.menu.querySelectorAll<HTMLElement>('[role="group"]')]
const group = (m: Mounted, label: string) => groupsOf(m).find((g) => g.getAttribute('aria-label') === label)
const choicesOf = (m: Mounted, label: string) => [
  ...(group(m, label)?.querySelectorAll<HTMLButtonElement>('button') ?? []),
]
const choice = (m: Mounted, label: string, value: string) =>
  choicesOf(m, label).find((b) => b.dataset.value === value) as HTMLButtonElement
/** What the group shows as set, and what it marks as the default. */
const marks = (m: Mounted, label: string) => ({
  set: choicesOf(m, label).flatMap((b) => (b.getAttribute('aria-pressed') === 'true' ? [b.dataset.value] : [])),
  fallback: choicesOf(m, label).flatMap((b) => {
    const mark = b.querySelector('.view-menu-default') as HTMLElement
    return getComputedStyle(mark).visibility === 'visible' ? [b.dataset.value] : []
  }),
})
/** The menu's width box, or `null` where it has none. */
const widthBox = (m: Mounted) => m.menu.querySelector<HTMLInputElement>('.field-width input')

beforeAll(async () => {
  await init()
})

beforeEach(async () => {
  await page.viewport(1280, 800)
})

afterEach(() => {
  document.body.replaceChildren()
})

describe('the flags in ⋯', () => {
  it.each([
    ['rxm', '', ['optimization']],
    ['llvm', '', ['optimization']],
    ['clif', '', ['optimization', 'Cranelift']],
    ['asm', '', ['optimization', 'Cranelift', 'target']],
    ['tm', '--encoding symbolic', ['optimization', 'encoding']],
    ['tm', '--encoding binary', ['optimization', 'encoding', 'width']],
  ] as const)('of a view of %s at “%s” are %j', (kind, line, names) => {
    const m = mount(kind, line)
    const width = widthBox(m) === null ? [] : ['width']
    expect([...groupsOf(m).map((g) => g.getAttribute('aria-label')), ...width]).toEqual(names)
    expect(choicesOf(m, 'optimization').map((b) => b.getAttribute('aria-label'))).toEqual(['-O0', '-O1', '-O2'])
    if (kind === 'tm')
      expect(choicesOf(m, 'encoding').map((b) => b.dataset.value)).toEqual(['unary', 'binary', 'symbolic'])
  })

  it('press what the line itself sets, and mark what is in force where it sets nothing', () => {
    const m = mount('tm', '')
    expect(marks(m, 'optimization')).toEqual({ set: [], fallback: ['0'] })
    expect(marks(m, 'encoding')).toEqual({ set: [], fallback: ['symbolic'] })
    const [o0, o1] = choicesOf(m, 'optimization')
    expect(o0).toHaveAccessibleName('-O0')
    expect(o0).toHaveAccessibleDescription('the default')
    expect(o1?.hasAttribute('aria-description')).toBe(false)

    const set = mount('tm', '--optimize --encoding=unary')
    expect(marks(set, 'optimization')).toEqual({ set: ['2'], fallback: ['0'] })
    expect(marks(set, 'encoding')).toEqual({ set: ['unary'], fallback: ['symbolic'] })
  })

  it('name Cranelift’s listings, and mark the one the level gives as its level is picked', async () => {
    const m = mount('clif', '')
    expect(choicesOf(m, 'Cranelift').map((b) => b.firstChild?.textContent)).toEqual(['as built', 'optimized'])
    expect(marks(m, 'Cranelift')).toEqual({ set: [], fallback: ['none'] })
    expect(choice(m, 'Cranelift', 'none')).toHaveAccessibleDescription(
      "the default, redextape's lowering, before Cranelift's passes",
    )
    await userEvent.click(choice(m, 'optimization', '2'))
    expect(m.menu.matches(':popover-open'), 'the menu stays open').toBe(true)
    expect(marks(m, 'Cranelift')).toEqual({ set: [], fallback: ['speed'] })
    expect(choice(m, 'Cranelift', 'none')).toHaveAccessibleDescription(
      "redextape's lowering, before Cranelift's passes",
    )
    await userEvent.click(choice(m, 'Cranelift', 'none'))
    expect(m.applied.at(-1)).toBe('-O2 --cranelift-opt none')
    expect(marks(m, 'Cranelift')).toEqual({ set: ['none'], fallback: ['speed'] })
    await userEvent.click(choice(m, 'optimization', '2'))
    expect(marks(m, 'Cranelift')).toEqual({ set: ['none'], fallback: ['none'] })
  })

  it('of an asm view name its target and its listings, and mark what is in force', async () => {
    const m = mount('asm', '')
    expect(choicesOf(m, 'target').map((b) => [b.firstChild?.textContent, b.title])).toEqual([
      ['x86-64', ASM_COPY.x86Hint],
      ['arm64', ASM_COPY.arm64Hint],
    ])
    expect(choicesOf(m, 'Cranelift').map((b) => [b.firstChild?.textContent, b.title])).toEqual([
      ['as built', ''],
      ['optimized', ''],
    ])
    expect(marks(m, 'target')).toEqual({ set: [], fallback: ['x86-64'] })
    expect(marks(m, 'Cranelift')).toEqual({ set: [], fallback: ['none'] })
    await userEvent.click(choice(m, 'target', 'arm64'))
    await userEvent.click(choice(m, 'optimization', '2'))
    expect(m.applied).toEqual(['--target arm64', '--target arm64 -O2'])
    expect(marks(m, 'target')).toEqual({ set: ['arm64'], fallback: ['x86-64'] })
    expect(marks(m, 'Cranelift')).toEqual({ set: [], fallback: ['speed'] })
    await userEvent.click(choice(m, 'target', 'arm64'))
    expect(m.applied.at(-1)).toBe('-O2')
  })

  it('of an asm view end with the emitter, whose one choice so far is clif, and say why llvm is none', () => {
    const m = mount('asm', '')
    const all = [...m.menu.querySelectorAll<HTMLElement>('.view-menu-group')]
    expect(all.map((g) => [g.getAttribute('role'), g.getAttribute('aria-label')]).at(-1)).toEqual([
      'radiogroup',
      'emitter',
    ])
    const [clif, llvm] = [...(all.at(-1)?.querySelectorAll<HTMLButtonElement>('[role="radio"]') ?? [])]
    expect([clif?.textContent, clif?.getAttribute('aria-checked'), clif?.disabled]).toEqual(['clif', 'true', false])
    expect([llvm?.textContent, llvm?.getAttribute('aria-checked'), llvm?.disabled]).toEqual(['llvm', 'false', true])
    expect(llvm?.title).toBe(ASM_COPY.llvmTooltip)
    clif?.click()
    llvm?.click()
    expect(m.applied).toEqual([])
  })

  it('tell of the target that is about to be picked, before it is', async () => {
    // AWAY FROM WHERE THE MENU IS TO OPEN, or the pointer may stand on a choice as it does.
    await page.elementLocator(document.body).hover({ position: { x: 2, y: 2 } })
    const m = mount('asm', '')
    expect(m.intent).not.toHaveBeenCalled()
    await userEvent.hover(choice(m, 'target', 'arm64'))
    await until(() => m.intent.mock.calls.length > 0, 'the rest to be told of')
    expect(m.intent.mock.calls).toEqual([['arm64']])
    choice(m, 'target', 'x86-64').focus()
    expect(m.intent).toHaveBeenLastCalledWith('x86-64')
    expect(m.applied).toEqual([])
  })

  it('rewrite a flag where it stands, and a second press takes it out, the menu staying open on the choice', async () => {
    const m = mount('rxm', '--no-opt dce --opt-level 1 --opt inline')
    const o2 = choice(m, 'optimization', '2')
    await userEvent.click(o2)
    expect(m.applied).toEqual(['--no-opt dce -O2 --opt inline'])
    expect(m.input.value, 'the box follows').toBe('--no-opt dce -O2 --opt inline')
    expect(marks(m, 'optimization').set).toEqual(['2'])
    await userEvent.keyboard('{Enter}')
    expect(m.applied.at(-1)).toBe('--no-opt dce --opt inline')
    expect(marks(m, 'optimization').set).toEqual([])
    expect([m.menu.matches(':popover-open'), document.activeElement]).toEqual([true, o2])
  })

  it('take each choice as a Tab stop', async () => {
    const m = mount('tm', '--encoding symbolic')
    expect(document.activeElement, 'the menu opens on its first choice').toBe(choice(m, 'optimization', '0'))
    await userEvent.tab()
    expect(document.activeElement).toBe(choice(m, 'optimization', '1'))
    await userEvent.tab()
    await userEvent.tab()
    expect(document.activeElement).toBe(choice(m, 'encoding', 'unary'))
  })

  it('take out the flag the machine picked refuses, and have a width only where the machine has one', async () => {
    const m = mount('tm', '--encoding binary --field-width 8 -O1')
    expect(widthBox(m)?.value).toBe('8')
    await userEvent.click(choice(m, 'encoding', 'symbolic'))
    expect(m.applied).toEqual(['--encoding symbolic -O1'])
    expect(widthBox(m), 'gone from the menu').toBeNull()
    await userEvent.click(choice(m, 'encoding', 'symbolic'))
    expect(m.force.line).toBe('-O1')
    expect(widthBox(m), 'the default machine is symbolic too').toBeNull()
    await userEvent.click(choice(m, 'encoding', 'unary'))
    expect(m.force.line).toBe('-O1 --encoding unary')
    expect(widthBox(m)?.value, 'back at auto').toBe('')

    const tapes = mount('tm', '--encoding symbolic --reg-tapes 3')
    await userEvent.click(choice(tapes, 'encoding', 'binary'))
    expect(tapes.applied).toEqual(['--encoding binary'])
  })

  it('have the width typed, and auto for none', async () => {
    const m = mount('tm', '--encoding binary -O1')
    const box = widthBox(m) as HTMLInputElement
    expect([box.value, box.placeholder]).toEqual(['', 'auto'])
    await userEvent.click(box)
    await userEvent.keyboard('16{Enter}')
    expect(m.applied).toEqual(['--encoding binary -O1 --field-width 16'])
    await userEvent.keyboard('{Control>}a{/Control}{Backspace}{Enter}')
    expect(m.applied.at(-1)).toBe('--encoding binary -O1')
    expect(m.menu.matches(':popover-open'), 'the menu stays open').toBe(true)
  })

  it.each(['auto', '0'])('show --field-width %s as auto', (width) => {
    expect(widthBox(mount('tm', `--encoding binary --field-width ${width}`))?.value).toBe('')
  })

  it('rewrite the line in force and not a refused one, whose message goes', async () => {
    const m = mount('rxm', '-O1')
    await userEvent.click(m.input)
    await userEvent.keyboard('{Control>}a{/Control}--opt{Enter}')
    expect(m.message.matches(':popover-open'), 'precondition: refused').toBe(true)
    choice(m, 'optimization', '2').click()
    expect(m.applied).toEqual(['-O2'])
    expect([m.input.value, m.input.getAttribute('aria-invalid')]).toEqual(['-O2', null])
    expect(m.message.matches(':popover-open')).toBe(false)
  })

  it('leave a line as it is that has no room for the flag, and say why under the box', async () => {
    const line = Array.from({ length: 51 }, () => '--opt=dce').join(' ')
    expect([parseLine('rxm', line).ok, isTooLong(`${line} -O2`)], 'precondition').toEqual([true, true])
    const m = mount('rxm', line)
    await userEvent.click(choice(m, 'optimization', '2'))
    expect(m.applied).toEqual([])
    expect(marks(m, 'optimization').set).toEqual([])
    expect([m.message.matches(':popover-open'), m.message.textContent]).toEqual([true, 'This line is too long.'])
    expect([m.input.value, m.input.getAttribute('aria-invalid')], 'the line in force, not marked').toEqual([line, null])
    await userEvent.click(choice(m, 'optimization', '1'))
    expect(m.message.matches(':popover-open'), 'said again').toBe(true)
    await userEvent.click(m.menu.querySelector('.view-menu-group-label') as HTMLElement)
    await userEvent.click(m.input)
    expect(m.message.matches(':popover-open'), 'gone at a press elsewhere, and no refusal of the box’s own').toBe(false)
  })

  it('follow a line that changes elsewhere, and drop a width being typed that its machine has no use for', async () => {
    const m = mount('tm', '--encoding binary')
    await userEvent.click(widthBox(m) as HTMLInputElement)
    await userEvent.keyboard('8')
    m.force.line = '--encoding binary -O2'
    m.flags.sync()
    expect(marks(m, 'optimization').set).toEqual(['2'])
    expect(widthBox(m)?.value, 'the entry stays while the machine has a width').toBe('8')
    m.force.line = '--encoding symbolic'
    m.flags.sync()
    expect(marks(m, 'encoding').set).toEqual(['symbolic'])
    expect(widthBox(m)).toBeNull()
    expect(m.menu.contains(document.activeElement), 'the focus stays in the menu').toBe(true)
    expect(m.applied).toEqual([])
    expect(m.message.matches(':popover-open'), 'nothing is said of it').toBe(false)
  })
})

describe('the look of the flags in ⋯', () => {
  /** Where the text `el` starts with is drawn. */
  const textAt = (el: Element): number => {
    const range = document.createRange()
    range.selectNodeContents(el.firstChild as Node)
    return range.getBoundingClientRect().left
  }

  it('starts each group’s name where its choices’ text does, smaller and dim', () => {
    const m = mount('tm', '--encoding binary')
    const text = choice(m, 'optimization', '0')
    const names = [...m.menu.querySelectorAll('.view-menu-group-label, .field-width')]
    expect(names.map((el) => el.firstChild?.textContent)).toEqual(['optimization', 'encoding', 'width'])
    const [size, colour] = [Number.parseFloat(getComputedStyle(text).fontSize), getComputedStyle(text).color]
    const mark = text.querySelector('.view-menu-default') as HTMLElement
    for (const el of names) {
      const name = el.firstChild?.textContent
      expect
        .soft(Math.abs(textAt(el) - textAt(text)), `${name}: where the choices’ text starts`)
        .toBeLessThanOrEqual(0.5)
      expect.soft(Number.parseFloat(getComputedStyle(el).fontSize), `${name}: smaller`).toBeLessThan(size)
      expect.soft(getComputedStyle(el).color, `${name}: dim`).toBe(getComputedStyle(mark).color)
      expect.soft(getComputedStyle(el).color).not.toBe(colour)
    }
  })

  it('ends the default’s row with the word, and stays as wide as a choice is pressed', async () => {
    const m = mount('rxm', '')
    const [o0, o2] = [choice(m, 'optimization', '0'), choice(m, 'optimization', '2')]
    const mark = o0.querySelector('.view-menu-default') as HTMLElement
    expect(Math.abs(centreOf(mark) - centreOf(o0)), 'on the choice’s own line').toBeLessThanOrEqual(2)
    expect(rect(o0).right - rect(mark).right).toBeLessThan(12)
    const [menu, row] = [rect(m.menu), rect(o2)]
    const plain = getComputedStyle(o2).fontWeight
    await userEvent.click(o2)
    expect(Number(getComputedStyle(o2).fontWeight), 'heavier, as a checked choice is').toBeGreaterThan(Number(plain))
    expect([rect(m.menu).width, rect(o2).height]).toEqual([menu.width, row.height])
  })
})
