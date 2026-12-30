import type { Panel } from './panel'
import type { ClifCompiled, ClifLoad, LlvmCompiled, LlvmTrap } from './protocol'

/**
 * WHAT A CLIF OR LLVM VIEW'S LISTING SAYS WHILE IT HAS NO LINES: that its package loads, that the load failed, with a
 * Retry, or why the program has no listing. One module for the two views, which differ in their words, and in the two
 * things the llvm view alone has words for: a module being written, and a package that trapped.
 */

/** One view's words. */
export type PackageCopy = {
  readonly loading: string
  readonly failed: string
  readonly retry: string
  /**
   * The Retry's name and tooltip. **NAMED FOR WHAT IT LOADS**, so a reader's list of buttons tells it from another
   * view's Retry on the page; **STARTING WITH THE WORD IT SHOWS**, so a spoken "click Retry" still finds it.
   */
  readonly retryName: string
  declined(why: string): string
  /** For a package that is in while no listing has come; a view with none goes on saying it loads. */
  readonly writing?: string
  /** For a package that trapped, whose fault that is and not the program's (`LlvmCompiled`). */
  readonly trapped?: Readonly<Record<LlvmTrap, string>>
}

/** The words for `name`'s package and listing, a leg as its view's title has it. */
export const packageCopy = (name: string): PackageCopy => ({
  loading: `Loading ${name}…`,
  failed: `${name} could not be loaded.`,
  retry: 'Retry',
  retryName: `Retry loading ${name}`,
  declined: (why) => `No ${name} for this program: ${why}`,
})

export type PackageNotice =
  | { readonly kind: 'loading' }
  | { readonly kind: 'failed' }
  | { readonly kind: 'declined'; readonly text: string }
  | { readonly kind: 'writing' | 'trapped'; readonly text: string }

/**
 * What the listing area of the view with `copy`'s words says instead of the listing, or `null` when it shows the
 * listing. `program` is what the view was handed, an `error` in it being why it has no listing.
 *
 * **THE PROGRAM'S ANSWER COMES FIRST**: a listing or a reason already received is what the view shows, so the load's
 * state speaks only while the view has neither. **NOR WHILE THE LEG CANNOT RUN**: `reason`, the leg's, is `''` while
 * nothing stops it, and otherwise says why no listing is coming, as the view's step bar does, every view's way.
 */
export function packageNotice(
  copy: PackageCopy,
  load: ClifLoad,
  program: ClifCompiled | LlvmCompiled | null,
  reason: string,
): PackageNotice | null {
  if (program !== null) {
    if (!('error' in program)) return null
    const trapped = 'trapped' in program ? program.trapped : null
    return trapped !== null && copy.trapped !== undefined
      ? { kind: 'trapped', text: copy.trapped[trapped] }
      : { kind: 'declined', text: program.error }
  }
  if (reason !== '') return null
  if (load === 'ready' && copy.writing !== undefined) return { kind: 'writing', text: copy.writing }
  return load === 'failed' ? { kind: 'failed' } : { kind: 'loading' }
}

/**
 * The notice's element: on the page while there is one to say, at the top of the listing's body, and a `status` region,
 * so a change of what it says is read out. **ONE ELEMENT, FILLED AGAIN ONLY WHEN THE WORDS CHANGE** (`#said`), since
 * every frame draws it and a region filled again says itself again.
 */
export class NoticeLine {
  #el = document.createElement('p')
  /** What `#el` says, or `null` while it is off the page. */
  #said: string | null = null
  #listing: Panel
  #copy: PackageCopy
  #retryClass: string
  #retry: () => void

  constructor(listing: Panel, copy: PackageCopy, retryClass: string, retry: () => void) {
    this.#listing = listing
    this.#copy = copy
    this.#retryClass = retryClass
    this.#retry = retry
    this.#el.className = 'clif-notice'
    this.#el.setAttribute('role', 'status')
  }

  /**
   * Put `notice`'s words at the top of the listing's body, or take them away. **A RETRY WITH THE FOCUS HANDS IT TO THE
   * LISTING'S TOGGLE** when removed, so clearing a notice never leaves focus nowhere.
   */
  draw(notice: PackageNotice | null): void {
    const said = notice === null ? null : 'text' in notice ? `${notice.kind} ${notice.text}` : notice.kind
    if (said === this.#said) return
    this.#said = said
    const focused = this.#el.contains(document.activeElement)
    if (notice === null) this.#el.remove()
    else {
      this.#el.replaceChildren(...this.#content(notice))
      if (!this.#el.isConnected) this.#listing.body.prepend(this.#el)
    }
    if (focused && !this.#el.contains(document.activeElement)) this.#listing.toggle.focus()
  }

  /** A notice's words, and after a failure's, the Retry that asks for the load again. */
  #content(notice: PackageNotice): (string | HTMLElement)[] {
    const copy = this.#copy
    switch (notice.kind) {
      case 'loading':
        return [copy.loading]
      case 'declined':
        return [copy.declined(notice.text)]
      case 'writing':
      case 'trapped':
        return [notice.text]
      case 'failed': {
        const button = document.createElement('button')
        button.type = 'button'
        button.className = this.#retryClass
        button.textContent = copy.retry
        // THE NAME IS ALSO THE TOOLTIP, so hovering shows what a screen reader says; it starts with the button's text.
        button.setAttribute('aria-label', copy.retryName)
        button.title = copy.retryName
        button.addEventListener('click', this.#retry)
        return [copy.failed, ' ', button]
      }
    }
  }
}
