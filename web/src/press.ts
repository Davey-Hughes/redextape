/**
 * The press a click ended, `mine` unless it was a menu's to take or not the main button's, how far it went, and whether
 * it was a finger's.
 */
export type Press = { readonly mine: boolean; readonly far: number; readonly touch: boolean }

/**
 * Whether a menu is open: a popover the browser closes on Escape and on a press outside it. Not a manual one, the flags
 * box's message, which neither closes, so that a press or an Escape made while it shows is still the page's.
 */
export const menuOpen = (doc: Document): boolean => doc.querySelector(':popover-open:not([popover="manual"])') !== null

/**
 * Follow the pointer's presses in `root`, and answer, once each, the press the click being handled ended: `null` for a
 * click that came with none, the keyboard's or a screen reader's.
 */
export function trackPress(root: HTMLElement): () => Press | null {
  const doc = root.ownerDocument
  /** The press the next click would end: where it was pressed, and the furthest the pointer has been from there. */
  let press: { id: number; x: number; y: number; mine: boolean; far: number; touch: boolean } | null = null
  // THE FURTHEST, NOT WHERE IT ENDED: a drag out and back ends where it began, and it was still a drag. Heard on the
  // document, in the capture phase, so a move off `root` or one a handler stops still counts.
  const move = (e: PointerEvent) => {
    if (press === null || e.pointerId !== press.id) return
    press.far = Math.max(press.far, Math.hypot(e.clientX - press.x, e.clientY - press.y))
  }
  const release = () => doc.removeEventListener('pointermove', move, true)
  root.addEventListener(
    'pointerdown',
    (e) => {
      release()
      // A PRESS WITH A MENU OPEN IS THE MENU'S: the browser closes the menu on it, and the click it ends does only
      // that, as Escape there does. Read here, before the menu's light dismiss, which follows the press.
      const mine = e.isPrimary && e.button === 0 && !menuOpen(doc)
      press = { id: e.pointerId, x: e.clientX, y: e.clientY, mine, far: 0, touch: e.pointerType === 'touch' }
      doc.addEventListener('pointermove', move, true)
    },
    { capture: true },
  )
  return () => {
    const p = press
    press = null
    release()
    return p
  }
}
