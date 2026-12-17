import { SECOND_CLICK_MS } from './notice'
import { type Press, trackPress } from './press'
import { DRAG_THRESHOLD } from './separator'

/**
 * Whether `press` was a drag, which selects the text, as Shift extends a selection. Not read off the selection, which a
 * double-click makes too. **A FINGER'S NEVER IS**: it slips further than a mouse, and the browser sends a click for a tap
 * alone.
 */
const dragged = (press: Press): boolean => !press.touch && press.far > DRAG_THRESHOLD

/**
 * THE STRIP'S LINE, SHOWN WHOLE ON DEMAND. The strip is one row, where `style.css` cuts `line` short of the link
 * sentence; a click anywhere in `bar`, the row `line` is in, opens it over the page, and another closes it. From the
 * keyboard `line` is the button: Enter and Space do the same, and Escape closes it. `aria-expanded` is the state, which
 * the stylesheet reads.
 */
export function createStripToggle(
  line: HTMLElement,
  bar: HTMLElement,
): {
  /** Whether there is a line to show whole. While there is none `line` is no button, and whether it was open is kept. */
  offer(on: boolean): void
} {
  let offered = false
  let open = false
  let catching: ReturnType<typeof setTimeout> | null = null

  const paint = (): void => {
    if (offered) {
      line.setAttribute('role', 'button')
      line.setAttribute('aria-expanded', String(open))
      line.setAttribute('aria-description', 'shows the whole line')
      line.tabIndex = 0
    } else for (const name of ['role', 'aria-expanded', 'aria-description', 'tabindex']) line.removeAttribute(name)
  }
  const toggle = (): void => {
    open = !open
    paint()
  }

  /**
   * Hold the place round a click at `x`, `y`, which the bar is about to leave, for a double-click's second click, which
   * would otherwise land on the view under it. **ONLY ROUND THE CLICK**: one made elsewhere in that time is meant for
   * the view there. Nothing is held for a click in the strip's own row, which the bar never leaves.
   */
  const catchSecondClick = (x: number, y: number): void => {
    const strip = bar.closest<HTMLElement>('.strip')
    if (strip === null) return
    const row = strip.getBoundingClientRect()
    if (y >= row.top) return
    strip.style.setProperty('--caught-across', `${x - row.left}px`)
    strip.style.setProperty('--caught-up', `${row.top - y}px`)
    strip.classList.add('strip-catching')
    if (catching !== null) clearTimeout(catching)
    catching = setTimeout(() => {
      catching = null
      strip.classList.remove('strip-catching')
    }, SECOND_CLICK_MS)
  }

  const takePress = trackPress(bar)
  bar.addEventListener('click', (e) => {
    // A CLICK WITH NO PRESS OF ITS OWN IS A SCREEN READER'S (`detail` 0): a press that ended in no click is not its.
    const press = e.detail === 0 ? null : takePress()
    if (!offered || e.shiftKey || (press !== null && (!press.mine || dragged(press)))) return
    if (open && press !== null) catchSecondClick(e.clientX, e.clientY)
    toggle()
    // WHEREVER IN THE BAR IT WAS, so Escape closes what the click opened.
    line.focus({ preventScroll: true })
  })
  line.addEventListener('keydown', (e) => {
    if (!offered || e.target !== line || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      if (!e.repeat) toggle()
    } else if (e.key === 'Escape' && open && document.querySelector(':popover-open') === null) {
      // USED, so the link's clear leaves this press alone (`link-clear.ts`'s `escapeClears`).
      e.preventDefault()
      toggle()
    }
  })
  return {
    offer(on) {
      if (on === offered) return
      offered = on
      paint()
    },
  }
}
