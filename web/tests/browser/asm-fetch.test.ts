import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { commands, userEvent } from 'vitest/browser'
import { INTENT_MS } from '../../src/clif-intent'
import { LAYOUT_STORAGE_KEY } from '../../src/layout'
import { BLINK_MATCH, CASE_MS, MC_ARM64_MATCH, MC_X86_MATCH, watchedUrls } from './asm-fixture'
import { hearSessionWorkers, sleep } from './clif-fixture'
import { frame, mountAt, pageCentreOf, resetToFirstLoad, stateIdle, toggle, until } from './harness'
import { codePanelOf, codeRows, targetChoice } from './mc-fixture'

/**
 * Zero-fetch-without-intent browser checks for Blink and asm: neither the default workspace, nor CLIF's passive
 * machine-code panel (x86-64 or arm64), nor a pointer passing over or resting under the `asm` toggle may fetch Blink.
 */

const clif = () => document.querySelector<HTMLElement>('#views [data-kind="clif"]')
const stepOf = (pane: HTMLElement) => pane.querySelector('.step')?.textContent ?? ''
const control = (pane: HTMLElement, name: string) =>
  pane.querySelector<HTMLButtonElement>(`.controls button[aria-label="${name}"]`) as HTMLButtonElement

let ear: ReturnType<typeof hearSessionWorkers>

const fetchedAsmAssets = async (): Promise<string[]> =>
  (await watchedUrls('')).filter((u) => BLINK_MATCH.test(u) || MC_X86_MATCH.test(u) || MC_ARM64_MATCH.test(u))

const fetchedBlink = async (): Promise<string[]> => (await watchedUrls('')).filter((u) => BLINK_MATCH.test(u))

beforeAll(async () => {
  localStorage.removeItem(LAYOUT_STORAGE_KEY)
  ear = hearSessionWorkers()
  await commands.watchRequests('start', '')
  await mountAt(1280, 896)
}, 30_000)

afterAll(() => ear.restore())

describe('asm and Blink lazy loading without intent', () => {
  it('fetches nothing for the default workspace', async () => {
    await resetToFirstLoad()
    await until(stateIdle, 'the first compile')
    await sleep(1000)
    expect(
      ear.heard.filter((h) => ('request' in h ? h.request.kind : h.reply.kind) === 'asm-load'),
      'precondition: the page asked for no asm load',
    ).toEqual([])
    expect(await fetchedAsmAssets()).toEqual([])
  })

  it('fetches nothing when a pointer passes over the asm toggle', async () => {
    expect(await fetchedAsmAssets(), 'precondition: nothing fetched before the pointer came').toEqual([])
    const asmToggle = toggle('asm')
    const [over, past] = [pageCentreOf(asmToggle), pageCentreOf(toggle('lambda'))]
    const heard: string[] = []
    for (const type of ['pointermove', 'pointerleave']) asmToggle.addEventListener(type, () => heard.push(type))
    // Fake timers keep two Playwright mouse round-trips from looking like a rest on a slow host.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    try {
      await commands.mouse('move', over.x, over.y)
      await commands.mouse('move', past.x, past.y)
      vi.advanceTimersByTime(2 * INTENT_MS)
    } finally {
      vi.useRealTimers()
    }
    expect(heard.slice(0, 1), 'precondition: the pointer moved on the asm toggle').toEqual(['pointermove'])
    expect(heard.at(-1), 'precondition: and left it').toBe('pointerleave')
    await sleep(400)
    expect(await fetchedAsmAssets()).toEqual([])
  })

  it('fetches nothing when the asm toggle appears under a stationary pointer', async () => {
    expect(await fetchedAsmAssets(), 'precondition: nothing fetched before the pointer came').toEqual([])
    const asmToggle = toggle('asm')
    const before = asmToggle.getBoundingClientRect()
    const [x, y] = [before.left + before.width / 2, before.top + before.height / 2]
    const at = pageCentreOf(asmToggle)

    // Replace the toggle with a same-sized placeholder while parking the pointer so restoring it triggers pointerover without pointermove.
    const placeholder = document.createElement('span')
    placeholder.style.cssText = `display:inline-block;width:${before.width}px;height:${before.height}px`
    asmToggle.replaceWith(placeholder)
    await frame()
    await commands.mouse('move', at.x, at.y)
    await sleep(INTENT_MS + 100)

    const heard: string[] = []
    const hear = (e: Event) => {
      if (e.target instanceof Element && e.target.closest('button.view-toggle[data-shows="asm"]') !== null)
        heard.push(e.type)
    }
    for (const type of ['pointerover', 'pointermove']) document.addEventListener(type, hear, true)
    try {
      placeholder.replaceWith(asmToggle)
      await frame()
      const box = asmToggle.getBoundingClientRect()
      expect(
        x >= box.left && x <= box.right && y >= box.top && y <= box.bottom,
        'precondition: the asm toggle drawn under the pointer',
      ).toBe(true)
      await sleep(INTENT_MS + 250)
      expect(heard, 'precondition: the browser sent pointerover').toContain('pointerover')
      expect(
        heard.filter((t) => t === 'pointermove'),
        'no pointermove on the toggle',
      ).toEqual([])
      expect(await fetchedAsmAssets()).toEqual([])
    } finally {
      if (placeholder.isConnected) placeholder.replaceWith(asmToggle)
      for (const type of ['pointerover', 'pointermove']) document.removeEventListener(type, hear, true)
    }
  })

  it(
    'fetches zero Blink assets when CLIF passive machine-code panel opens x86-64, switches to arm64, and steps',
    async () => {
      await userEvent.click(toggle('clif'))
      await until(() => clif()?.querySelector('.clif-row.is-next') !== null, 'a clif view at its step 0')
      const pane = clif() as HTMLElement

      await userEvent.click(codePanelOf(pane).querySelector('.panel-toggle') as HTMLElement)
      await until(() => codeRows(pane).length > 0, 'the passive panel to show x86-64 rows')
      await userEvent.click(targetChoice(pane, 'arm64'))
      await until(() => targetChoice(pane, 'arm64').getAttribute('aria-checked') === 'true', 'arm64 chosen')
      await until(() => codeRows(pane).length > 0, 'the passive panel to show arm64 rows')

      for (let step = 1; step <= 3; step += 1) {
        await userEvent.click(control(pane, 'one step forward'))
        await until(() => stepOf(pane).startsWith(`step ${step} of`), `the clif view to reach step ${step}`)
      }
      await sleep(1000)
      expect(await fetchedBlink()).toEqual([])
    },
    CASE_MS,
  )
})
