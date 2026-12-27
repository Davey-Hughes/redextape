import { cdp } from 'vitest/browser'
import { until } from './until'

/**
 * A window's height in CSS px, and how many of the screen's pixels one of the page's is: its `devicePixelRatio`, as the
 * browser's zoom or another screen makes it. **CSS `zoom` GOES WITH IT**, on the test's own page: CDP changes the
 * number alone, and the browser's zoom also lays the page out at that scale, where an element's greatest height is less.
 */
type WindowSize = { readonly height: number; readonly scale: number }

/**
 * Call `run` in a WINDOW 900 pixels wide of the size `from`, at the page's own scale unless it gives one, handing it
 * `set`, which changes that size: the top-level page's viewport, through CDP's `Emulation.setDeviceMetricsOverride`, the
 * command Playwright's `setViewportSize` sends, with the test's iframe sized to that viewport. Chromium alone has it.
 *
 * **BOTH ARE PUT BACK, AND THE WINDOW IS WAITED FOR UNTIL IT IS**, so the files after this one run in the page they
 * expect: the frame's style first, which cannot throw, then the viewport, screen, scale and orientation that
 * Playwright's own override sets for a desktop page, each read from the page before this one changed anything.
 */
export async function inWindow(
  from: Partial<WindowSize>,
  run: (set: (to: Partial<WindowSize>) => Promise<void>) => Promise<void>,
): Promise<void> {
  const box = (window.frameElement as HTMLElement).parentElement as HTMLElement
  const saved = box.style.cssText
  const top = window.parent
  const now = () => ({
    width: top.innerWidth,
    height: top.innerHeight,
    screenWidth: top.screen.width,
    screenHeight: top.screen.height,
    deviceScaleFactor: top.devicePixelRatio,
    orientation: { angle: top.screen.orientation.angle, type: top.screen.orientation.type },
  })
  const was = now()
  const session = cdp()
  const send = (width: number, height: number, deviceScaleFactor: number) =>
    session.send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      screenWidth: was.screenWidth,
      screenHeight: was.screenHeight,
      deviceScaleFactor,
      mobile: false,
      // THE DOM SAYS `landscape-primary`, CDP `landscapePrimary`.
      screenOrientation: {
        angle: was.orientation.angle,
        type: was.orientation.type.replace(/-(\w)/, (_, c: string) => c.toUpperCase()) as
          | 'landscapePrimary'
          | 'landscapeSecondary'
          | 'portraitPrimary'
          | 'portraitSecondary',
      },
    })
  let size: WindowSize = { height: was.height, scale: was.deviceScaleFactor }
  const set = async (to: Partial<WindowSize>): Promise<void> => {
    size = { ...size, ...to }
    await send(900, size.height, size.scale)
    await until(
      () => innerHeight === size.height && devicePixelRatio === size.scale,
      'the window to take its size and scale',
    )
    // LAST, so what watches a box's size in the screen's pixels hears of both at once, as it does of the browser's zoom.
    document.documentElement.style.zoom = size.scale === was.deviceScaleFactor ? '' : String(size.scale)
  }
  let failed: { readonly error: unknown } | null = null
  try {
    box.style.cssText = 'width: 100vw; height: 100vh; transform: none;'
    await set(from)
    await run(set)
  } catch (error) {
    failed = { error }
  }
  try {
    document.documentElement.style.zoom = ''
    box.style.cssText = saved
    await send(was.width, was.height, was.deviceScaleFactor)
    await until(() => JSON.stringify(now()) === JSON.stringify(was), 'the page to be as it was')
  } catch (restore) {
    // THE CASE'S OWN FAILURE IS NOT REPLACED BY THE RESTORE'S: both are reported, the case's first.
    if (failed !== null) throw new AggregateError([failed.error, restore], 'the case failed, and so did the restore')
    throw restore
  }
  if (failed !== null) throw failed.error
}
