import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { cdp, commands, page, userEvent } from 'vitest/browser'
import { AsmPane } from '../../src/asm-pane'
import { LambdaPane } from '../../src/lambda-pane'
import { LlvmPane } from '../../src/llvm-pane'
import type { PaneEvents } from '../../src/pane-chrome'
import { createPanel } from '../../src/panel'
import { BOUNDARY_KEY_STEP, type Shares } from '../../src/panel-stack'
import type { RxmPanels } from '../../src/rxm-pane'
import { RxmPane } from '../../src/rxm-pane'
import { DRAG_THRESHOLD } from '../../src/separator'
import { TmPane } from '../../src/tm-pane'
import { sourceViewHeader } from '../../src/view-header'
import { FACT3, frameOf } from '../node/rxm-fixtures'
import { chromiumOnly, mousePointerId } from './engine'
import {
  boundary,
  controlState,
  drag,
  frame,
  inertEvents,
  pageCentreOf,
  panelOf,
  panelToggle,
  region,
  until,
} from './harness'
import { expectRows, loadViews, MACHINE_VIEWS, maximise, mount as mountView, VIEWS } from './machine-views'

/**
 * THE BOUNDARIES BETWEEN A VIEW'S REGIONS, AND THE HEADER THAT IS A HANDLE FOR ONE — the view layouts spec §11.2,
 * `panel-stack.ts`. Held on an rxm view built directly, as `rxm-pane.test.ts` builds one: it has three regions on a
 * view of the program, the listing, the row of registers and call stack, and the heap, so a drag has a region that
 * must NOT move. `panel-maximise.test.ts` has the maximise button and `panel-sizes-stored.test.ts` the workspace.
 *
 * **EVERY DRAG IS THE DRIVER'S OWN WHERE ONE MOVE IS ENOUGH** (`userEvent.dragAndDrop`: a press, a move, a release).
 * A case that needs more than the driver gives makes its own pointer events. A finger is a real touch
 * through CDP, which only Chromium has.
 */

const CONTROLS = controlState(true, 'step 3 of 55')

/**
 * A view of `FACT3` in a host `height` by `width`, on the page, with a frame drawn: 800 px wide by default, the rxm
 * view's medium arrangement (`machine-row.ts`), three regions, the heap's its own.
 */
function mount(
  o: { height?: number; width?: number; panels?: RxmPanels; sizes?: Shares; on?: Partial<PaneEvents> } = {},
) {
  const sizes = vi.fn<(s: Shares) => void>()
  const panel = vi.fn<(name: string, open: boolean) => void>()
  const host = document.createElement('section')
  host.className = 'pane'
  host.dataset.kind = 'rxm'
  host.style.height = `${o.height ?? 900}px`
  host.style.width = `${o.width ?? 800}px`
  document.body.append(host)
  const pane = new RxmPane(host, inertEvents({ panelSizes: sizes, panel, ...o.on }), o.panels ?? {}, o.sizes ?? {})
  pane.setProgram(FACT3)
  pane.render(frameOf({ pc: 3, next: 3 }), CONTROLS)
  return { host, pane, sizes, panel }
}

const height = (host: HTMLElement, name: string) => region(host, name).getBoundingClientRect().height
const heights = (host: HTMLElement) => ({
  listing: height(host, 'listing'),
  machine: height(host, 'machine'),
  heap: height(host, 'heap'),
})
const boundaries = (host: HTMLElement) => [...host.querySelectorAll<HTMLElement>('.panel-boundary')]
const header = (host: HTMLElement, name: string) => panelOf(host, name).querySelector('.panel-header') as HTMLElement
/** The last shares a gesture reported. */
const last = (sizes: ReturnType<typeof vi.fn>): Shares => sizes.mock.calls.at(-1)?.[0] as Shares

let mouseId: number

/** A pointer event of this file's own making on `el`, at `y`, for what the driver's one-move drag cannot do. */
const fire = (el: HTMLElement, type: string, y: number): void => {
  const box = el.getBoundingClientRect()
  el.dispatchEvent(
    new PointerEvent(type, {
      pointerId: mouseId,
      bubbles: true,
      cancelable: true,
      clientX: box.left + box.width / 2,
      clientY: y,
      isPrimary: true,
      button: 0,
      pointerType: 'mouse',
    }),
  )
}

/** What a frame px is in the top-level page's px, where `commands.mouse` lands: the tests run in a scaled frame. */
const scale = (): number => (window.frameElement as HTMLElement).getBoundingClientRect().width / innerWidth

/** The frame's point `x`, `y` in the top-level page's px. */
const pageAt = (x: number, y: number): { x: number; y: number } => {
  const f = (window.frameElement as HTMLElement).getBoundingClientRect()
  return { x: f.left + x * scale(), y: f.top + y * scale() }
}

/**
 * How far a title case drags: a whole number of the page's px in the scaled frame the tests run in. Playwright's
 * Firefox moves the mouse by whole page px, so any other distance can land up to a page px off, which in the frame can
 * be past the ±0.5 px the cases allow.
 */
const PULL = 50

/**
 * A finger's press at `el`'s centre, a move of `dy` px and its release, sent through CDP as a real touch: `pressed`
 * looks right after the press, and `moved` a frame after the move.
 */
async function finger(el: HTMLElement, dy: number, pressed: () => void, moved: () => void): Promise<void> {
  const at = pageCentreOf(el)
  let down = false
  let after = false
  const heard = () => {
    after = true
  }
  el.addEventListener(
    'pointerdown',
    () => {
      down = true
    },
    { once: true },
  )
  el.addEventListener('pointermove', heard, { once: true })
  el.addEventListener('pointercancel', heard, { once: true })
  await cdp().send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [at] })
  try {
    await until(() => down, 'the finger’s press')
    pressed()
    await cdp().send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: at.x, y: at.y + dy * scale() }],
    })
    await until(() => after, 'the finger’s move')
    await frame()
    moved()
  } finally {
    // LIFTED WHATEVER FAILED: a finger left down would hold the tab's touch for every case and file after this one.
    await cdp().send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  }
  await frame()
}

const middle = (el: HTMLElement): number => el.getBoundingClientRect().top + el.getBoundingClientRect().height / 2

loadViews()

// A VIEWPORT AS WIDE AND AS TALL AS A VIEW: a real press aimed past the page's edge lands on nothing.
beforeAll(async () => {
  await page.viewport(1280, 1000)
  // THE PAGE'S FONTS FIRST, ASKED FOR BY NAME, since nothing on the page has used them yet: a line's height is the
  // font's, and a floor of five lines and a header's height settle as the fonts arrive.
  await Promise.all([document.fonts.load('12px "Hack"'), document.fonts.load('12px "Inter"')])
  mouseId = await mousePointerId()
})

afterEach(() => {
  document.body.innerHTML = ''
})

describe('the boundaries of a view', () => {
  it('are drawn under each open region that has an open region below it, and named for the two', () => {
    const { host } = mount()
    expect(boundaries(host).map((b) => b.getAttribute('aria-label'))).toEqual([
      'resize listing and registers and call stack',
      'resize registers and call stack and heap',
    ])
    for (const b of boundaries(host)) {
      expect(b.getAttribute('role')).toBe('separator')
      expect(b.getAttribute('aria-orientation')).toBe('horizontal')
      expect(b.tabIndex).toBe(0)
      expect(b.getAttribute('aria-valuemin')).toBe('0')
      expect(b.getAttribute('aria-valuemax')).toBe('100')
    }
    // DIRECTLY UNDER THE UPPER REGION, and as tall as the gap the lower one kept above itself, which it takes.
    expect(boundary(host, 'listing', 'machine').previousElementSibling).toBe(region(host, 'listing'))
    expect(boundary(host, 'machine', 'heap').previousElementSibling).toBe(region(host, 'machine'))
    expect(boundary(host, 'listing', 'machine').getBoundingClientRect().height).toBe(8)
    expect(
      region(host, 'machine').getBoundingClientRect().top - region(host, 'listing').getBoundingClientRect().bottom,
      'the boundary is the whole of what parts the two regions',
    ).toBe(8)
    // THE UPPER REGION'S PART OF THE TWO, from the shares they are built with: the listing's two of three, and an
    // even half for the row and the heap.
    expect(boundary(host, 'listing', 'machine').getAttribute('aria-valuenow')).toBe('67')
    expect(boundary(host, 'machine', 'heap').getAttribute('aria-valuenow')).toBe('50')
  })

  it('part the view two, one and one, the shares its regions are built with', () => {
    const { host } = mount()
    const h = heights(host)
    expect(h.listing / h.machine, 'the listing is twice the row').toBeCloseTo(2, 1)
    expect(h.machine, 'the row and the heap are even').toBeCloseTo(h.heap, 0)
    expect(host.scrollHeight, 'precondition: the view does not scroll').toBe(host.clientHeight)
  })

  it('skip a closed region, and are drawn beside it again once it is open', async () => {
    const { host } = mount()
    await userEvent.click(panelToggle(host, 'registers'))
    expect(boundaries(host), 'one of the row’s two panels is still open').toHaveLength(2)
    await userEvent.click(panelToggle(host, 'stack'))
    await frame()
    expect(boundaries(host).map((b) => b.getAttribute('aria-label'))).toEqual(['resize listing and heap'])
    expect(boundary(host, 'listing', 'heap').previousElementSibling, 'under the upper of the two').toBe(
      region(host, 'listing'),
    )
    await userEvent.click(panelToggle(host, 'heap'))
    await frame()
    expect(boundaries(host), 'one open region has nothing to be parted from').toHaveLength(0)
    await userEvent.click(panelToggle(host, 'heap'))
    await userEvent.click(panelToggle(host, 'stack'))
    await frame()
    expect(boundaries(host)).toHaveLength(2)
  })

  it('draw nothing at rest or under the pointer, and a line for the keyboard’s focus', async () => {
    const { host } = mount()
    const b = boundary(host, 'listing', 'machine')
    expect(getComputedStyle(b, '::before').content, 'at rest').toBe('none')
    await userEvent.hover(b)
    expect(getComputedStyle(b, '::before').content, 'under the pointer').toBe('none')
    expect(getComputedStyle(b).cursor, 'the pointer is what says it can be held').toBe('grab')
    panelToggle(host, 'listing').focus()
    // `Tab` FROM THE LISTING'S LAST CONTROL: its maximise button, the last thing in its header.
    ;(panelOf(host, 'listing').querySelector('.panel-maximise') as HTMLElement).focus()
    await userEvent.keyboard('{Tab}')
    // THE LISTING'S GRID IS THE NEXT STOP, THEN THE BOUNDARY.
    if (document.activeElement !== b) await userEvent.keyboard('{Tab}')
    expect(document.activeElement, 'precondition: Tab reaches the boundary').toBe(b)
    expect(b.matches(':focus-visible'), 'precondition: a key’s focus').toBe(true)
    expect(getComputedStyle(b, '::before').content, 'under the keyboard’s focus').not.toBe('none')
    expect(getComputedStyle(b, '::before').height).toBe('2px')
  })
})

describe('a drag of a boundary', () => {
  it('moves the two regions it parts and no other, and the view does not grow', async () => {
    const { host, sizes } = mount()
    const before = heights(host)
    await drag(host, boundary(host, 'machine', 'heap'), -60)
    const after = heights(host)
    expect(after.machine, 'the row above gave 60 px').toBeCloseTo(before.machine - 60, 0)
    expect(after.heap, 'the heap below took them').toBeCloseTo(before.heap + 60, 0)
    expect(after.listing, 'the listing, which the boundary does not part, moved').toBeCloseTo(before.listing, 1)
    expect(host.scrollHeight, 'the view grew').toBe(host.clientHeight)
    // ONE REPORT A GESTURE, with a share for each of the two regions it parted and for no other, adding up to what
    // the two had: one and one.
    expect(sizes).toHaveBeenCalledTimes(1)
    const s = last(sizes)
    expect(Object.keys(s).sort()).toEqual(['heap', 'machine'])
    expect((s.machine as number) + (s.heap as number)).toBeCloseTo(2, 2)
    expect((s.heap as number) / (s.machine as number)).toBeCloseTo(after.heap / after.machine, 2)
  })

  it('stops where a neighbour would go under its floor of five rows', async () => {
    const { host } = mount()
    const body = panelOf(host, 'heap').querySelector('.rxm-heap') as HTMLElement
    const floor = Number.parseFloat(getComputedStyle(body).minHeight)
    expect(floor, 'precondition: the heap’s body has a floor').toBeGreaterThan(50)
    expect(body.getBoundingClientRect().height, 'precondition: and is over it').toBeGreaterThan(floor + 50)
    const before = heights(host)
    await drag(host, boundary(host, 'machine', 'heap'), 600)
    expect(body.getBoundingClientRect().height, 'the heap’s body is not at its floor').toBeCloseTo(floor, 0)
    const after = heights(host)
    expect(after.machine + after.heap, 'the two regions’ heights do not add up to what they did').toBeCloseTo(
      before.machine + before.heap,
      0,
    )
    expect(after.listing, 'a drag past the floor took from a region it does not part').toBeCloseTo(before.listing, 1)
    expect(host.scrollHeight, 'the view grew').toBe(host.clientHeight)
  })

  /**
   * **A DRAG THAT COULD NOT MOVE ITS BOUNDARY WRITES NOTHING.** A gesture's first frame gives every open region its
   * measured height as its share, and in a view too short for its floors those are the floors': committed, they
   * would replace two, one and one with the floors' ratio, for the next view tall enough to show the difference.
   */
  it('writes nothing where neither neighbour has room to give, and leaves the shares as they are built', async () => {
    const { host, sizes } = mount({ height: 360 })
    const shares = () => ['listing', 'machine', 'heap'].map((n) => region(host, n).style.getPropertyValue('--share'))
    expect(host.scrollHeight, 'precondition: the view is too short for its floors, and scrolls').toBeGreaterThan(
      host.clientHeight,
    )
    expect(shares(), 'precondition: the shares the regions are built with').toEqual(['2', '1', '1'])
    const before = heights(host)
    await drag(host, boundary(host, 'listing', 'machine'), -40)
    expect(heights(host), 'a boundary between two regions on their floors moved').toEqual(before)
    expect(sizes, 'a drag that moved nothing stored shares').not.toHaveBeenCalled()
    expect(shares(), 'the regions were left the heights the gesture measured as their shares').toEqual(['2', '1', '1'])
    // AND THE SAME FOR THE KEYS: a step into a floor is no step.
    boundary(host, 'listing', 'machine').focus()
    await userEvent.keyboard('{ArrowUp}')
    await frame()
    expect(sizes, 'a key that moved nothing stored shares').not.toHaveBeenCalled()
    expect(shares()).toEqual(['2', '1', '1'])
  })

  /**
   * **A DRAG STORES THE TWO REGIONS IT PARTS, AND LEAVES EVERY OTHER REGION THE SHARE IT HAD.** In a view 500 px tall
   * the row and the heap are on their floors and the listing has room over its own. A drag between the listing and
   * the row moves those two; the heap is on its floor before it and after it, at the share it is built with. With
   * every open region given its measured height as its share, the heap's floor would be stored as its share, to
   * show as a taller heap in the next view tall enough for the difference.
   */
  it('stores a share for the two regions it parts and for no other, one on its floor among them', async () => {
    const { host, sizes } = mount({ height: 500 })
    const body = panelOf(host, 'heap').querySelector('.rxm-heap') as HTMLElement
    const floor = Number.parseFloat(getComputedStyle(body).minHeight)
    expect(body.getBoundingClientRect().height, 'precondition: the heap is on its floor').toBeCloseTo(floor, 0)
    expect(host.scrollHeight, 'precondition: the view does not scroll').toBe(host.clientHeight)
    const before = heights(host)
    expect(before.listing, 'precondition: the listing has 40 px to give over its floor').toBeGreaterThan(148 + 40)
    await drag(host, boundary(host, 'listing', 'machine'), -30)
    const after = heights(host)
    expect(after.listing, 'precondition: the drag moved the boundary').toBeCloseTo(before.listing - 30, 0)
    expect(after.machine).toBeCloseTo(before.machine + 30, 0)
    expect(after.heap, 'the heap moved').toBeCloseTo(before.heap, 1)
    expect(Object.keys(last(sizes)).sort(), 'a region the boundary does not part was given a share').toEqual([
      'listing',
      'machine',
    ])
    expect(
      region(host, 'heap').style.getPropertyValue('--share'),
      'the heap is not at the share it is built with',
    ).toBe('1')
    expect(host.scrollHeight, 'the view grew').toBe(host.clientHeight)
  })

  /**
   * **THE TWO SHARES A DRAG STORES ARE IN THE MEASURE OF THE REGIONS THAT WERE OVER THEIR FLOORS.** In a view 575 px
   * tall, with the row stored at half a share, the row is on its floor and the listing and the heap are over theirs,
   * sharing what the row leaves two to one. A drag between the listing and the row leaves the heap exactly where it
   * was only if the two new shares are worth what the heap's is: a pixel is worth what the listing and the heap say,
   * and not what the row's floor would add to them.
   */
  it('leaves a region over its floor exactly where it was, where one of the two it parts began on its floor', async () => {
    const { host, sizes } = mount({ height: 575, sizes: { machine: 0.5 } })
    const body = (name: string, sel: string) => panelOf(host, name).querySelector(sel) as HTMLElement
    const over = (el: HTMLElement) =>
      el.getBoundingClientRect().height - Number.parseFloat(getComputedStyle(el).minHeight)
    expect(over(body('registers', '.rxm-registers')), 'precondition: the row is on its floor').toBeCloseTo(0, 0)
    expect(over(body('heap', '.rxm-heap')), 'precondition: the heap is over its floor').toBeGreaterThan(5)
    expect(over(body('listing', '.rxm-listing')), 'precondition: the listing has 40 px to give').toBeGreaterThan(40)
    expect(host.scrollHeight, 'precondition: the view does not scroll').toBe(host.clientHeight)
    const before = heights(host)
    await drag(host, boundary(host, 'listing', 'machine'), -30)
    await frame()
    const after = heights(host)
    expect(after.listing, 'precondition: the drag moved the boundary').toBeCloseTo(before.listing - 30, 0)
    expect(after.machine).toBeCloseTo(before.machine + 30, 0)
    expect(after.heap, 'the heap moved as the drag ended').toBeCloseTo(before.heap, 1)
    expect(Object.keys(last(sizes)).sort()).toEqual(['listing', 'machine'])
  })

  /**
   * **A STORED SHARE KEEPS ITS RATIO HOWEVER SMALL THE VIEW'S SHARES ARE, AND IS NEVER 0**, which `workspace.ts`
   * refuses, and the whole stored workspace with it. Rounded to a ten-thousandth, the heap's share here would
   * come to nothing, and the three regions' to 2, 1 and 1 of a ten-thousandth: the heap would leave its floor as
   * the drag ended.
   */
  it('stores a share that keeps its ratio, and is not 0, however small the shares it starts from', async () => {
    const { host, sizes } = mount({ height: 1700, sizes: { listing: 0.0001, machine: 0.0001, heap: 0.0001 } })
    const before = heights(host)
    expect(before.heap, 'precondition: three even shares draw three even regions').toBeCloseTo(before.listing, 0)
    // THIS FILE'S OWN POINTER EVENTS: in a view this tall the boundary is below the window, where the driver's
    // pointer cannot press it.
    const b = boundary(host, 'machine', 'heap')
    const y = middle(b)
    fire(b, 'pointerdown', y)
    fire(b, 'pointermove', y + 2000)
    await frame()
    fire(b, 'pointerup', y + 2000)
    await frame()
    const floor = Number.parseFloat(
      getComputedStyle(panelOf(host, 'heap').querySelector('.rxm-heap') as HTMLElement).minHeight,
    )
    expect(
      (panelOf(host, 'heap').querySelector('.rxm-heap') as HTMLElement).getBoundingClientRect().height,
      'the heap is not on its floor once the drag has ended',
    ).toBeCloseTo(floor, 0)
    const stored = last(sizes)
    expect(
      (stored.machine as number) / (stored.heap as number),
      'the two shares’ ratio is not the two heights’',
    ).toBeCloseTo(heights(host).machine / heights(host).heap, 1)
    for (const [name, share] of Object.entries(stored)) {
      expect(share, `${name}’s share`).toBeGreaterThan(0)
      expect(Number.isFinite(share), `${name}’s share is finite`).toBe(true)
    }
  })

  /**
   * **A GESTURE ON ANOTHER BOUNDARY ENDS THE ONE BEFORE IT.** An arrow key held on one boundary is a gesture until
   * its release, and a press on another boundary's header moves no focus, so nothing else ends the first; left
   * going, the second would be given the first's measurements: the heights of the listing and the row, written to
   * the row and the heap.
   */
  it('ends a key’s gesture on one boundary when another boundary is dragged, and moves the right two regions', async () => {
    const { host, sizes } = mount()
    const before = heights(host)
    const shared = before.listing + before.machine + before.heap
    const step = BOUNDARY_KEY_STEP * shared
    const first = boundary(host, 'listing', 'machine')
    first.focus()
    // HELD: a `keydown` and no `keyup`.
    first.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
    await frame()
    expect(heights(host).listing, 'precondition: the held key moved the first boundary a step').toBeCloseTo(
      before.listing + step,
      0,
    )
    const second = boundary(host, 'machine', 'heap')
    const y = middle(second)
    fire(second, 'pointerdown', y)
    fire(second, 'pointermove', y - 30)
    await frame()
    fire(second, 'pointerup', y - 30)
    await frame()
    const after = heights(host)
    expect(after.listing, 'the listing, which the second boundary does not part, moved').toBeCloseTo(
      before.listing + step,
      0,
    )
    expect(after.heap, 'the heap did not take 30 px').toBeCloseTo(before.heap + 30, 0)
    expect(after.machine, 'the row did not give a step to the listing and 30 px to the heap').toBeCloseTo(
      before.machine - step - 30,
      0,
    )
    expect(sizes, 'each gesture reports once').toHaveBeenCalledTimes(2)
    first.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowDown', bubbles: true }))
  })

  /**
   * **A GESTURE ENDS AT ITS POINTER'S RELEASE, WHEREVER THAT LANDS.** A view taken off the page under a press takes
   * the pointer's capture with it, put back or not, and the release goes to whatever is under the pointer: the
   * boundary hears none, and a stack waiting on it would go on holding the gesture. With one held it draws no
   * boundary and writes no share, so the view would keep the boundaries it had, whatever was opened or closed
   * after. **A KEY'S GESTURE DOES NOT GET THERE IN THIS BROWSER**: a focused boundary hears its `blur` while it is
   * still on the page, and commits, for a removal, a `replaceChildren` and a move to another parent.
   */
  it('does not go on holding a pointer’s gesture whose view left the page under the press', async () => {
    const { host, sizes } = mount()
    const before = heights(host)
    const b = boundary(host, 'machine', 'heap')
    const y = middle(b)
    fire(b, 'pointerdown', y)
    fire(b, 'pointermove', y - 30)
    await frame()
    expect(heights(host).heap, 'precondition: the drag is under way').toBeCloseTo(before.heap + 30, 0)
    const parent = host.parentElement as HTMLElement
    host.remove()
    await frame()
    parent.append(host)
    await frame()
    // THE RELEASE, ON THE PAGE'S BODY: the boundary no longer holds the pointer.
    document.body.dispatchEvent(
      new PointerEvent('pointerup', {
        pointerId: mouseId,
        bubbles: true,
        isPrimary: true,
        button: 0,
        pointerType: 'mouse',
      }),
    )
    await frame()
    await userEvent.click(panelToggle(host, 'heap'))
    await frame()
    expect(
      boundaries(host).map((x) => x.getAttribute('aria-label')),
      'the boundary beside a region closed since is still drawn',
    ).toEqual(['resize listing and registers and call stack'])
    expect(b.dataset.dragging, 'the boundary is still drawn held').toBeUndefined()
    // WHAT THE DRAG HAD MOVED IS KEPT, as a drag that ends is: one report, of the two regions it parted.
    expect(sizes).toHaveBeenCalledTimes(1)
    expect(Object.keys(last(sizes)).sort()).toEqual(['heap', 'machine'])
  })

  /**
   * **A POINTER THAT OVERSHOOTS A FLOOR HAS TO COME ALL THE WAY BACK BEFORE THE BOUNDARY FOLLOWS IT.** Held with this
   * file's own pointer events, since the driver's drag is one move. With the two kept as one number, the boundary
   * would leave the floor the moment the pointer turned, 2,000 px away from it.
   */
  it('follows a pointer that overshot a floor only once it is back', async () => {
    const { host } = mount()
    const b = boundary(host, 'machine', 'heap')
    const before = heights(host)
    const y = middle(b)
    fire(b, 'pointerdown', y)
    fire(b, 'pointermove', y - 2000)
    await frame()
    const atFloor = heights(host)
    expect(atFloor.machine, 'precondition: the row above reached its floor').toBeLessThan(before.machine - 20)
    fire(b, 'pointermove', y - 1000)
    await frame()
    expect(heights(host).machine, 'the boundary left the floor with the pointer still past it').toBeCloseTo(
      atFloor.machine,
      1,
    )
    fire(b, 'pointermove', y - 10)
    await frame()
    expect(heights(host).machine, 'the boundary is not 10 px from where the press was').toBeCloseTo(
      before.machine - 10,
      0,
    )
    fire(b, 'pointerup', y - 10)
  })
})

describe('a panel’s header, as the handle for the boundary above it', () => {
  it('says so with the pointer where a boundary lies above it, on its title too, and nowhere else', async () => {
    const { host } = mount()
    expect(header(host, 'listing').dataset.resizes, 'the first region has no boundary above').toBeUndefined()
    expect(getComputedStyle(header(host, 'listing')).cursor).not.toBe('grab')
    // A PRESS ON A TITLE WHOSE HEADER IS NO HANDLE IS ONLY EVER A CLICK.
    expect(getComputedStyle(panelToggle(host, 'listing')).cursor, 'the listing’s title').toBe('pointer')
    for (const name of ['registers', 'stack', 'heap']) {
      expect(header(host, name).dataset.resizes, name).toBe('true')
      expect(getComputedStyle(header(host, name)).cursor, name).toBe('grab')
      expect(getComputedStyle(panelToggle(host, name)).cursor, `${name}’s title`).toBe('grab')
      // EVERY OTHER CONTROL ON THE BAR KEEPS ITS OWN POINTER.
      expect(getComputedStyle(maximise(host, name)).cursor, `${name}’s maximise button`).toBe('pointer')
    }
    // CLOSED, THE HEAP TAKES NO SHARE AND HAS NO BOUNDARY ABOVE IT.
    await userEvent.click(panelToggle(host, 'heap'))
    await frame()
    expect(header(host, 'heap').dataset.resizes, 'a closed region’s header').toBeUndefined()
  })

  it('drags that boundary by a real press on the bar’s empty part', async () => {
    const { host, sizes } = mount()
    const before = heights(host)
    await drag(host, header(host, 'heap'), -60)
    const after = heights(host)
    expect(after.heap, 'the heap did not take 60 px').toBeCloseTo(before.heap + 60, 0)
    expect(after.machine).toBeCloseTo(before.machine - 60, 0)
    expect(after.listing).toBeCloseTo(before.listing, 1)
    expect(sizes).toHaveBeenCalledTimes(1)
  })

  it("in a view wide enough for one row, is the heap's too: it drags the boundary above the row", async () => {
    const { host, sizes } = mount({ width: 1000 })
    expect(panelOf(host, 'heap').parentElement, 'precondition: the heap is in the row').toBe(region(host, 'machine'))
    expect(header(host, 'heap').dataset.resizes).toBe('true')
    expect(getComputedStyle(header(host, 'heap')).cursor).toBe('grab')
    const before = { listing: height(host, 'listing'), machine: height(host, 'machine') }
    await drag(host, header(host, 'heap'), -60)
    expect(height(host, 'machine'), 'the row did not take 60 px').toBeCloseTo(before.machine + 60, 0)
    expect(height(host, 'listing')).toBeCloseTo(before.listing - 60, 0)
    expect(Object.keys(last(sizes)).sort()).toEqual(['listing', 'machine'])
  })

  it('and a double click on it puts the listing and the row back', async () => {
    // BUILT WITH THE SHARES A DRAG WOULD HAVE STORED, so the double click is the first gesture the header takes.
    const { host, sizes } = mount({ width: 1000, sizes: { listing: 1, machine: 3, heap: 0.8 } })
    expect(panelOf(host, 'heap').parentElement, 'precondition: the heap is in the row').toBe(region(host, 'machine'))
    expect(height(host, 'machine') / height(host, 'listing'), 'precondition: drawn at the stored shares').toBeCloseTo(
      3,
      1,
    )
    await userEvent.dblClick(header(host, 'heap'))
    await frame()
    expect(height(host, 'listing') / height(host, 'machine'), 'the shares they are built with').toBeCloseTo(2, 1)
    // THE TWO HOLD NO SHARE OF THEIR OWN AGAIN, and the heap's waits for its region's return.
    expect(last(sizes)).toEqual({ heap: 0.8 })
  })

  it('leaves a press on its other controls to the control, and a click on its title to the title', async () => {
    const { host, sizes, panel } = mount()
    const before = heights(host)
    // A REAL CLICK ON THE TITLE: the panel closes, and nothing was dragged.
    await userEvent.click(panelToggle(host, 'heap'))
    expect(panel).toHaveBeenCalledExactlyOnceWith('heap', false)
    await userEvent.click(panelToggle(host, 'heap'))
    await frame()
    expect(heights(host), 'a click on the title moved a boundary').toEqual(before)
    // A PRESS ON THE MAXIMISE BUTTON THAT MOVES LESS THAN THE THRESHOLD and lets go on it is the button's click. Before
    // the drag below, whose heights would fail first: a press the filter took at once, as it takes the header's empty
    // part, would hold the capture and send the click to the header.
    const button = maximise(host, 'heap')
    const pressed = button.getAttribute('aria-pressed')
    await drag(host, button, -2 / scale())
    expect(button.getAttribute('aria-pressed'), 'a short press did not press the maximise button').not.toBe(pressed)
    await userEvent.click(button)
    await frame()
    expect(heights(host), 'the heap put back from its maximise').toEqual(before)
    // AND A REAL DRAG THAT STARTS ON THE MAXIMISE BUTTON moves nothing: the press was the button's. It lets go off the
    // button, so the button's state cannot tell whether its click came.
    const [m, area] = [button.getBoundingClientRect(), host.getBoundingClientRect()]
    const at = { x: m.left - area.left + m.width / 2, y: m.top - area.top + m.height / 2 }
    await userEvent.dragAndDrop(host, host, { sourcePosition: { ...at }, targetPosition: { x: at.x, y: at.y - 60 } })
    await frame()
    expect(heights(host), 'a drag begun on the maximise button moved a boundary').toEqual(before)
    expect(sizes).not.toHaveBeenCalled()
  })

  it('drags that boundary by a press on its title that moves, and leaves the panel open', async () => {
    const { host, sizes, panel } = mount()
    const t = panelToggle(host, 'heap')
    const before = heights(host)
    await drag(host, t, -PULL)
    // THE CLICK FIRST: a release whose click reached the title closes the heap, which the heights would read as a drag
    // that never began.
    expect(panel, 'the drag opened or closed the heap').not.toHaveBeenCalled()
    expect(t.getAttribute('aria-expanded'), 'the heap is drawn closed').toBe('true')
    const after = heights(host)
    expect(after.heap, 'the heap did not take the drag').toBeCloseTo(before.heap + PULL, 0)
    expect(after.machine).toBeCloseTo(before.machine - PULL, 0)
    expect(after.listing).toBeCloseTo(before.listing, 1)
    expect(sizes).toHaveBeenCalledTimes(1)
    const body = panelOf(host, 'heap').querySelector('.rxm-heap') as HTMLElement
    expect(body.getBoundingClientRect().height, 'the heap’s body').toBeGreaterThan(0)
  })

  it('takes a press on its title moved 2 whole page px, short of the threshold, for a click, and one moved 3, past it, for a drag', async () => {
    // WHOLE PAGE PX EITHER SIDE OF THE THRESHOLD, so neither press lands across it in Playwright's Firefox, which moves
    // the mouse by whole page px.
    const [short, past] = [2 / scale(), 3 / scale()]
    expect(short, 'precondition: 2 page px fall short of the threshold').toBeLessThan(DRAG_THRESHOLD)
    expect(past, 'precondition: 3 page px pass it').toBeGreaterThan(DRAG_THRESHOLD)
    const { host, sizes, panel } = mount()
    const t = panelToggle(host, 'heap')
    const before = heights(host)
    await drag(host, t, -short)
    expect(panel, 'a press that moved less than the threshold').toHaveBeenCalledExactlyOnceWith('heap', false)
    expect(sizes).not.toHaveBeenCalled()
    await userEvent.click(t)
    await frame()
    expect(heights(host), 'the heap opened again').toEqual(before)
    await drag(host, t, -past)
    expect(heights(host).heap, 'a press that moved past the threshold').toBeCloseTo(before.heap + past, 0)
    expect(panel, 'a press that moved past the threshold opened or closed the heap').toHaveBeenCalledTimes(2)
  })

  it('takes a press on its title slid sideways for a drag that moves nothing, not for a click', async () => {
    const { host, sizes, panel } = mount()
    const t = panelToggle(host, 'heap')
    const box = t.getBoundingClientRect()
    expect(box.width, 'precondition: the title is wider than the slide').toBeGreaterThan(DRAG_THRESHOLD + 6)
    const before = heights(host)
    const y = box.top + box.height / 2
    const [from, to] = [pageAt(box.left + 3, y), pageAt(box.left + 3 + DRAG_THRESHOLD + 2, y)]
    await commands.mouse('down', from.x, from.y)
    await commands.mouse('up', to.x, to.y)
    await frame()
    expect(panel, 'a press slid along the title opened or closed the heap').not.toHaveBeenCalled()
    expect(t.getAttribute('aria-expanded'), 'the heap is drawn closed').toBe('true')
    expect(heights(host), 'a press slid sideways moved a boundary').toEqual(before)
    expect(sizes).not.toHaveBeenCalled()
  })

  it('is held from the moment a press on its title passes the threshold, and not before', async () => {
    const { host } = mount()
    const t = panelToggle(host, 'heap')
    const bar = header(host, 'heap')
    // WHOLE PAGE PX EITHER SIDE OF THE THRESHOLD, as in the case above: `commands.mouse` takes page px.
    expect(2 / scale(), 'precondition: 2 page px fall short of the threshold').toBeLessThan(DRAG_THRESHOLD)
    expect(3 / scale(), 'precondition: 3 page px pass it').toBeGreaterThan(DRAG_THRESHOLD)
    const at = pageCentreOf(t)
    let y = at.y
    await commands.mouse('down', at.x, y)
    try {
      y = at.y - 2
      await commands.mouse('move', at.x, y)
      expect(bar.dataset.dragging, 'held before the threshold').toBeUndefined()
      expect(getComputedStyle(t).cursor, 'before the threshold').toBe('grab')
      y = at.y - 3
      await commands.mouse('move', at.x, y)
      expect(bar.dataset.dragging, 'past the threshold').toBe('true')
      expect(getComputedStyle(t).cursor, 'past the threshold').toBe('grabbing')
    } finally {
      await commands.mouse('up', at.x, y)
    }
    expect(bar.dataset.dragging, 'after the release').toBeUndefined()
    expect(getComputedStyle(t).cursor, 'released').toBe('grab')
    expect(t.getAttribute('aria-expanded'), 'the heap is drawn closed').toBe('true')
  })

  it('keeps a double click on its title two clicks of the title, and the shares as they are stored', async () => {
    // THE HEAP IN THE ROW, whose title a close leaves under the pointer for the second click.
    const { host, sizes, panel } = mount({ width: 1000, sizes: { listing: 1, machine: 3, heap: 0.8 } })
    expect(panelOf(host, 'heap').parentElement, 'precondition: the heap is in the row').toBe(region(host, 'machine'))
    expect(height(host, 'machine') / height(host, 'listing'), 'precondition: drawn at the stored shares').toBeCloseTo(
      3,
      1,
    )
    const before = { listing: height(host, 'listing'), machine: height(host, 'machine') }
    await userEvent.dblClick(panelToggle(host, 'heap'))
    await frame()
    expect(panel.mock.calls).toEqual([
      ['heap', false],
      ['heap', true],
    ])
    expect(height(host, 'listing'), 'the listing').toBeCloseTo(before.listing, 0)
    expect(height(host, 'machine'), 'the row').toBeCloseTo(before.machine, 0)
    expect(sizes).not.toHaveBeenCalled()
  })

  it('leaves nothing pending after a press on its title whose release lands off its header', async () => {
    const { host, sizes, panel } = mount()
    const t = panelToggle(host, 'heap')
    const bar = header(host, 'heap')
    const box = t.getBoundingClientRect()
    const at = pageCentreOf(t)
    await commands.mouse('down', at.x, at.y)
    try {
      // THE HEADER GOES UP FROM UNDER THE PRESS, so the release lands off it.
      host.style.height = '700px'
      await frame()
      const under = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)
      expect(bar.contains(under), 'precondition: the header is still under the pointer').toBe(false)
    } finally {
      await commands.mouse('up', at.x, at.y)
    }
    const before = heights(host)
    await commands.mouse('move', at.x, at.y - 60 * scale())
    await frame()
    expect(bar.dataset.dragging, 'a move with no button pressed').toBeUndefined()
    expect(heights(host), 'a move with no button pressed moved a boundary').toEqual(before)
    expect(sizes).not.toHaveBeenCalled()
    expect(panel).not.toHaveBeenCalled()
  })

  it('leaves a press on its title alone whose view left the page before it passed the threshold', async () => {
    const { host, sizes } = mount()
    const t = panelToggle(host, 'heap')
    const bar = header(host, 'heap')
    const at = pageCentreOf(t)
    const to = { x: at.x, y: at.y - 60 * scale() }
    const thrown: string[] = []
    const heard = (e: ErrorEvent) => thrown.push(e.message)
    window.addEventListener('error', heard)
    try {
      await commands.mouse('down', at.x, at.y)
      try {
        host.remove()
        await frame()
        await commands.mouse('move', to.x, to.y)
        await frame()
        expect(thrown, 'the move past the threshold threw').toEqual([])
        expect(bar.dataset.dragging, 'a header off the page is drawn held').toBeUndefined()
      } finally {
        await commands.mouse('up', to.x, to.y)
      }
    } finally {
      window.removeEventListener('error', heard)
    }
    expect(sizes).not.toHaveBeenCalled()
  })

  it('ends a press on its title at a move with no button pressed, whose release never reached the page', async () => {
    const { host, sizes } = mount()
    const t = panelToggle(host, 'heap')
    const bar = header(host, 'heap')
    const at = pageCentreOf(t)
    await commands.mouse('down', at.x, at.y)
    // RELEASED PAST THE PAGE'S LEFT EDGE, which Playwright's Firefox never tells the page.
    await commands.mouse('up', -10, at.y)
    const before = heights(host)
    await commands.mouse('move', at.x, at.y - 60 * scale())
    await frame()
    expect(bar.dataset.dragging, 'a move with no button pressed').toBeUndefined()
    expect(heights(host), 'a move with no button pressed moved a boundary').toEqual(before)
    expect(sizes).not.toHaveBeenCalled()
  })

  it('ends a press on its title at its release, so a press elsewhere with no move between is not taken for it', async (ctx) => {
    chromiumOnly(ctx, 'a press with no move before it is CDP’s Input.dispatchMouseEvent, which only Chromium has')
    // CDP'S MOUSE, NOT PLAYWRIGHT'S, which moves before each press: a move with no button pressed ends a waiting press
    // by itself, and would hide whether the release did.
    const { host, sizes, panel } = mount()
    const t = panelToggle(host, 'heap')
    const bar = header(host, 'heap')
    const box = t.getBoundingClientRect()
    const at = pageCentreOf(t)
    const to = { x: at.x, y: at.y - 60 * scale() }
    await cdp().send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y, button: 'none', buttons: 0 })
    await cdp().send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: at.x,
      y: at.y,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    })
    await cdp().send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: at.x,
      y: at.y,
      button: 'left',
      buttons: 0,
      clickCount: 1,
    })
    await frame()
    expect(panel, 'precondition: the click closed the heap').toHaveBeenCalledExactlyOnceWith('heap', false)
    const under = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)
    expect(bar.contains(under), 'precondition: the heap’s header left the pointer').toBe(false)
    await cdp().send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: at.x,
      y: at.y,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    })
    try {
      await cdp().send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: to.x, y: to.y, button: 'left', buttons: 1 })
      await frame()
      expect(bar.dataset.dragging, 'a press elsewhere is held by the heap’s header').toBeUndefined()
    } finally {
      await cdp().send('Input.dispatchMouseEvent', {
        type: 'mouseReleased',
        x: to.x,
        y: to.y,
        button: 'left',
        buttons: 0,
        clickCount: 1,
      })
    }
    await frame()
    expect(sizes).not.toHaveBeenCalled()
  })

  /** A finger's press on a bar is left alone: a header is most of what a narrow view offers to scroll by. */
  it('leaves a finger’s press alone, which the boundary itself takes', async (ctx) => {
    chromiumOnly(ctx, 'a real touch is CDP’s Input.dispatchTouchEvent, which only Chromium has')
    const { host, sizes } = mount()
    const before = heights(host)
    const bar = header(host, 'heap')
    // ON THE TITLE FIRST, which a mouse's press that moves drags: a finger there is left alone as on the bar.
    const t = panelToggle(host, 'heap')
    await finger(
      t,
      -60,
      () => expect(bar.dataset.dragging, 'a finger’s press on the title drew the bar held').toBeUndefined(),
      () => expect(heights(host), 'a finger on the title dragged').toEqual(before),
    )
    // ALSO AT THE PRESS: the bar leaves a finger's pan to the browser, which cancels the pointer once the pan
    // starts, so the checks after the move hold only while a move comes before that cancel.
    await finger(
      bar,
      -60,
      () => expect(bar.dataset.dragging, 'a finger’s press on the bar drew it held').toBeUndefined(),
      () => expect(heights(host), 'a finger on the bar dragged').toEqual(before),
    )
    expect(bar.dataset.dragging, 'the bar is drawn held').toBeUndefined()
    expect(sizes).not.toHaveBeenCalled()
    const b = boundary(host, 'machine', 'heap')
    expect(getComputedStyle(b).touchAction, 'the boundary leaves a finger’s drag to the gesture').toBe('none')
    await finger(
      b,
      -60,
      () => expect(b.dataset.dragging, 'a finger’s press on the boundary').toBe('true'),
      () => expect(heights(host).heap, 'a finger on the boundary did not drag').toBeCloseTo(before.heap + 60, 0),
    )
  })

  /** An open hand over a handle, and a closed one from the press to the release: `data-dragging`. */
  it('draws an open hand at rest and a closed one while it is held', async () => {
    const { host } = mount()
    for (const el of [header(host, 'heap'), boundary(host, 'machine', 'heap')]) {
      expect(getComputedStyle(el).cursor, 'at rest').toBe('grab')
      const y = middle(el)
      fire(el, 'pointerdown', y)
      expect(el.dataset.dragging, 'from the press').toBe('true')
      expect(getComputedStyle(el).cursor, 'held').toBe('grabbing')
      fire(el, 'pointerup', y)
      expect(el.dataset.dragging, 'after the release').toBeUndefined()
      expect(getComputedStyle(el).cursor, 'released').toBe('grab')
    }
  })

  it('puts the two regions back to the shares they are built with at a double click on the bar', async () => {
    const { host, sizes } = mount()
    const before = heights(host)
    await drag(host, header(host, 'heap'), -60)
    expect(heights(host).heap, 'precondition: the drag moved the boundary').toBeGreaterThan(before.heap + 50)
    await userEvent.dblClick(header(host, 'heap'))
    await frame()
    expect(heights(host).heap).toBeCloseTo(before.heap, 0)
    expect(heights(host).machine).toBeCloseTo(before.machine, 0)
    // THE TWO HOLD NO SHARE OF THEIR OWN AGAIN, and the listing never had one stored.
    expect(Object.keys(last(sizes))).toEqual([])
  })

  /**
   * IN A NARROW VIEW THE CALL STACK HAS A REGION OF ITS OWN UNDER THE REGISTERS' (the after-the-try design's G1), a
   * part of the row's share: its header is the handle of the boundary between the two, and a drag of it stores the
   * row's share and the call stack's part of it.
   */
  it("in a narrow view, is the call stack's: it drags the boundary between the registers and the call stack", async () => {
    // A WINDOW THAT HOLDS THE WHOLE VIEW: the driver presses only where the window shows.
    await page.viewport(1280, 1700)
    try {
      const { host, sizes } = mount({ width: 420, height: 1600 })
      await frame()
      expect(header(host, 'stack').dataset.resizes, 'the call stack’s header').toBe('true')
      const body = panelOf(host, 'registers').querySelector('.rxm-registers') as HTMLElement
      const floor = Number.parseFloat(getComputedStyle(body).minHeight)
      expect(
        body.getBoundingClientRect().height - floor,
        'precondition: the registers’ body is over its floor by more than the drag',
      ).toBeGreaterThan(40)
      const all = () => ({ ...heights(host), stack: height(host, 'stack') })
      const before = all()
      await drag(host, header(host, 'stack'), -40)
      const after = all()
      expect(after.machine, 'the registers').toBeCloseTo(before.machine - 40, 0)
      expect(after.stack, 'the call stack').toBeCloseTo(before.stack + 40, 0)
      expect(after.listing, 'the listing').toBeCloseTo(before.listing, 0)
      expect(after.heap, 'the heap').toBeCloseTo(before.heap, 0)
      const s = last(sizes)
      expect(Object.keys(s).sort()).toEqual(['machine', 'stack'])
      expect(s.machine, 'the row keeps its share').toBeCloseTo(1, 2)
      expect(s.stack, 'the part drawn').toBeCloseTo(after.stack / (after.machine + after.stack), 2)
    } finally {
      await page.viewport(1280, 1000)
    }
  })
})

/**
 * IN A SHORT NARROW VIEW THE CALL STACK'S HEADER MOVES THE BOUNDARY ABOVE IT BOTH WAYS (the after-the-try design's
 * G1): at 900px tall a floor of five rows would hold the first panel and the call stack both on it, and the boundary
 * still. In narrow each keeps two.
 */
describe.each(MACHINE_VIEWS)('in a short narrow $kind view, the call stack’s header', (view) => {
  it('drags the boundary above it down to two rows of the call stack and up to two of the first panel', async () => {
    const { host, draw } = mountView(view, view.medium - 40, { height: 900 })
    draw({ depth: 12, cells: 1, boxes: 0, rows: { stack: 12, values: 64 } })
    await frame()
    await frame()
    expect(header(host, 'stack').dataset.resizes, 'precondition: the call stack’s header is a handle').toBe('true')
    const all = () => ({ ...heights(host), stack: height(host, 'stack') })
    for (const [dy, floor, grows] of [
      [120, 'stack', 'machine'],
      [-240, view.values, 'stack'],
    ] as const) {
      const before = all()
      await drag(host, header(host, 'stack'), dy)
      const after = all()
      expect(after[grows], `a drag of ${dy} px did not move the boundary`).toBeGreaterThan(before[grows] + 1)
      expect(after.listing, `a drag of ${dy} px: the listing`).toBeCloseTo(before.listing, 0)
      expect(after.heap, `a drag of ${dy} px: the heap`).toBeCloseTo(before.heap, 0)
      expectRows(host, floor, 2, `a drag of ${dy} px`)
    }
  })
})

describe.each(MACHINE_VIEWS)('in a $kind view, the heap’s title', (view) => {
  it('drags the boundary above the heap, and leaves it open', async () => {
    const { host, sizes } = mountView(view, view.medium + 40)
    const t = panelToggle(host, 'heap')
    expect(getComputedStyle(t).cursor, 'the title').toBe('grab')
    const before = height(host, 'heap')
    await drag(host, t, -PULL)
    expect(height(host, 'heap'), 'the heap did not take the drag').toBeCloseTo(before + PULL, 0)
    expect(t.getAttribute('aria-expanded'), 'the heap is drawn closed').toBe('true')
    expect(sizes).toHaveBeenCalledTimes(1)
  })
})

/**
 * IN NARROW THE CALL STACK'S TITLE IS A HANDLE FOR THE BOUNDARY BETWEEN THE FIRST PANEL AND THE CALL STACK, a part of
 * the row's share, so its commit stores the row's share and the call stack's part of it, as a drag of its header does.
 */
describe.each(MACHINE_VIEWS)('in a narrow $kind view, the call stack’s title', (view) => {
  it('drags the boundary between the first panel and the call stack, stores the pair, and leaves it open', async () => {
    // A WINDOW THAT HOLDS THE WHOLE VIEW: the driver presses only where the window shows.
    await page.viewport(1280, 1700)
    try {
      const { host, sizes } = mountView(view, view.medium - 40, { height: 1600 })
      await frame()
      const t = panelToggle(host, 'stack')
      expect(getComputedStyle(t).cursor, 'the title').toBe('grab')
      const body = panelOf(host, view.values).querySelector('.rxm-registers') as HTMLElement
      expect(
        body.getBoundingClientRect().height - Number.parseFloat(getComputedStyle(body).minHeight),
        'precondition: the first panel’s body is over its floor by more than the drag',
      ).toBeGreaterThan(PULL)
      const all = () => ({ ...heights(host), stack: height(host, 'stack') })
      const before = all()
      await drag(host, t, -PULL)
      expect(t.getAttribute('aria-expanded'), 'the call stack is drawn closed').toBe('true')
      const after = all()
      expect(after.stack, 'the call stack did not take the drag').toBeCloseTo(before.stack + PULL, 0)
      expect(after.machine, 'the first panel').toBeCloseTo(before.machine - PULL, 0)
      expect(after.listing, 'the listing').toBeCloseTo(before.listing, 0)
      expect(after.heap, 'the heap').toBeCloseTo(before.heap, 0)
      expect(sizes).toHaveBeenCalledTimes(1)
      const s = last(sizes)
      expect(Object.keys(s).sort()).toEqual(['machine', 'stack'])
      expect(s.stack, 'the part drawn').toBeCloseTo(after.stack / (after.machine + after.stack), 2)
    } finally {
      await page.viewport(1280, 1000)
    }
  })
})

describe('a boundary moved with the keys', () => {
  it('moves by a step a press, and reports once for a key held down', async () => {
    const { host, sizes } = mount()
    const b = boundary(host, 'machine', 'heap')
    const before = heights(host)
    const shared = before.listing + before.machine + before.heap
    b.focus()
    await userEvent.keyboard('{ArrowUp}')
    await frame()
    expect(heights(host).heap, 'one press is not one step').toBeCloseTo(before.heap + BOUNDARY_KEY_STEP * shared, 0)
    expect(sizes, 'a press and its release are one gesture').toHaveBeenCalledTimes(1)
    // HELD: three repeats and one release.
    await userEvent.keyboard('{ArrowDown>3/}')
    await frame()
    expect(heights(host).heap).toBeCloseTo(before.heap - 2 * BOUNDARY_KEY_STEP * shared, 0)
    expect(sizes, 'a held key reported at each repeat').toHaveBeenCalledTimes(2)
    expect(document.activeElement, 'the boundary lost the focus').toBe(b)
    expect(b.getAttribute('aria-valuenow'), 'the value did not follow the keys').not.toBe('50')
  })

  it('goes back to the shares the two regions are built with at Enter', async () => {
    const { host, sizes } = mount()
    const b = boundary(host, 'machine', 'heap')
    const before = heights(host)
    b.focus()
    await userEvent.keyboard('{ArrowUp}{ArrowUp}')
    await frame()
    expect(heights(host).heap, 'precondition: the keys moved the boundary').toBeGreaterThan(before.heap + 20)
    await userEvent.keyboard('{Enter}')
    await frame()
    expect(heights(host).heap).toBeCloseTo(before.heap, 0)
    expect(Object.keys(last(sizes))).toEqual([])
    expect(b.getAttribute('aria-valuenow')).toBe('50')
    expect(document.activeElement, 'the reset took the focus from the boundary').toBe(b)
  })

  it('and at a double click on the boundary itself', async () => {
    const { host } = mount()
    const b = boundary(host, 'machine', 'heap')
    const before = heights(host)
    await drag(host, b, -60)
    expect(heights(host).heap, 'precondition: the drag moved the boundary').toBeGreaterThan(before.heap + 50)
    await userEvent.dblClick(boundary(host, 'machine', 'heap'))
    await frame()
    expect(heights(host).heap).toBeCloseTo(before.heap, 0)
  })
})

describe('a view built with shares', () => {
  /**
   * **THE REGIONS THAT ARE OPEN FILL THE VIEW, WHATEVER THEIR SHARES ADD UP TO.** A share goes to `flex-grow`, and
   * where the factors of the growing items add up to less than 1 they take that much of the spare height and leave
   * the rest: a region that a drag left a share of a half, alone once the others were closed, would take half
   * its view.
   */
  it('fills the view with the one region left open, where its share is under 1', async () => {
    const { host } = mount({ sizes: { listing: 0.5, machine: 2.5 } })
    await userEvent.click(panelToggle(host, 'registers'))
    await userEvent.click(panelToggle(host, 'stack'))
    await userEvent.click(panelToggle(host, 'heap'))
    await frame()
    expect(boundaries(host), 'precondition: the listing is the one open region').toHaveLength(0)
    const [heap, view] = [panelOf(host, 'heap').getBoundingClientRect(), host.getBoundingClientRect()]
    expect(heap.bottom, 'the closed panels under the listing do not end at the view’s bottom').toBeCloseTo(
      view.bottom,
      0,
    )
    expect(height(host, 'listing'), 'the listing did not take the spare height').toBeGreaterThan(600)
  })

  it('draws each region at the share the workspace holds for it, and the others as they are built', () => {
    const { host } = mount({ sizes: { listing: 1, machine: 2 } })
    const h = heights(host)
    expect(h.machine / h.listing, 'the row is not twice the listing').toBeCloseTo(2, 1)
    expect(h.heap, 'the heap, with no share stored, is not the one it is built with').toBeCloseTo(h.listing, 0)
    expect(boundary(host, 'listing', 'machine').getAttribute('aria-valuenow')).toBe('33')
  })
})

describe('vertical space under .view-header', () => {
  const paneHost = (kind: string): HTMLElement => {
    const host = document.createElement('section')
    host.className = 'pane'
    host.dataset.kind = kind
    host.style.height = '900px'
    host.style.width = '800px'
    document.body.append(host)
    return host
  }

  const gapUnderHeader = (host: HTMLElement, selector: string): number => {
    const viewHeader = host.querySelector('.view-header') as HTMLElement
    const first = host.querySelector(selector) as HTMLElement
    return first.getBoundingClientRect().top - viewHeader.getBoundingClientRect().bottom
  }

  it('keeps an 8px gap above the first panel in source, rxm, clif, llvm and asm, and above tm and lambda bodies', async () => {
    const sourceHost = paneHost('source')
    const sourceHeader = sourceViewHeader()
    const outlineBody = document.createElement('div')
    outlineBody.className = 'outline'
    const outline = createPanel({ name: 'outline', label: 'outline', body: outlineBody, open: true })
    const editor = document.createElement('div')
    editor.id = 'editor'
    sourceHost.append(sourceHeader.el, outline.el, editor)

    const { host: rxmHost } = mount()
    const { host: clifHost } = mountView(VIEWS[1], 800)

    const asmHost = paneHost('asm')
    new AsmPane(asmHost, inertEvents())

    const llvmHost = paneHost('llvm')
    new LlvmPane(llvmHost, inertEvents())

    const tmHost = paneHost('tm')
    new TmPane(tmHost, inertEvents())

    const lambdaHost = paneHost('lambda')
    new LambdaPane(lambdaHost, inertEvents())

    await frame()

    expect(gapUnderHeader(sourceHost, '.panel'), 'source first panel').toBeCloseTo(8, 0)
    expect(gapUnderHeader(rxmHost, '.panel'), 'rxm first panel').toBeCloseTo(8, 0)
    expect(gapUnderHeader(clifHost, '.panel'), 'clif first panel').toBeCloseTo(8, 0)
    expect(gapUnderHeader(asmHost, '.panel'), 'asm first panel').toBeCloseTo(8, 0)
    expect(gapUnderHeader(llvmHost, '.panel'), 'llvm first panel').toBeCloseTo(8, 0)
    expect(gapUnderHeader(tmHost, '.tm-status'), 'tm status').toBeCloseTo(8, 0)
    expect(gapUnderHeader(lambdaHost, '.term'), 'lambda term').toBeCloseTo(8, 0)
  })
})
