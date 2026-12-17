import type { AsmConfig } from './asm-view'
import type { ClifSync } from './clif-sync'
import type { Currying, LanguageId } from './lsp-protocol'
import type { Listing } from './protocol'
import type { SessionClient } from './session-client'

/**
 * Milliseconds to wait after the last keystroke before posting a compile. The comments on `schedule`'s
 * body below have the load-bearing detail.
 */
export const DEBOUNCE_MS = 300

/**
 * `schedule` and its debounce timer. See `schedule`'s own doc below for what it does; this one is only about the
 * dependencies. A compile is a `supersede` and a `request` against the program's client, each told to the CLIF sync,
 * and nothing more.
 *
 * **THE LANGUAGE, THE CURRYING, THE ENCODING, THE WIDTH AND THE LISTING ARE THUNKS, READ AT EACH POST**: each is the
 * program's, which `main.ts` holds and a pick, a link or a view's gesture changes, and a change made during the
 * debounce must reach the post it delays. The gesture itself calls `schedule` (`main.ts`'s `chooseEncoding`), so this
 * factory listens to nothing.
 */
export function createCompile(deps: {
  client: SessionClient
  results: HTMLElement
  /** The language the source is written in, read at each post. */
  language: () => LanguageId
  /** How an rxML program's functions take their arguments, read at each post. */
  currying: () => Currying
  /** The program's encoding, read at each post: what a TM view's `⋯` menu last chose (`main.ts`). */
  encoding: () => string
  /** The program's field width, read at each post: `null` for auto (`field-width.ts`). */
  width: () => number | null
  /** The listing a CLIF view shows, read at each post as `width` is: `null` while none is shown. */
  clif: () => Listing | null
  /** Told that a run is scheduled, then what it carried, so that no `clif` request is posted ahead of its reply. */
  clifSync: Pick<ClifSync, 'scheduled' | 'ran'>
  /** Current leg-wide asm config (`null` when no asm view is shown) and its sync tracker. */
  asm?: () => AsmConfig | null
  asmSync?: Pick<ClifSync<AsmConfig>, 'scheduled' | 'ran'>
  /**
   * Store the program as it is posted: its text, and the encoding and width the compile was given. **NOT THE LISTING**,
   * which `clif` reads as `null` while no CLIF view is shown: the program's listing is the page's to store beside them.
   */
  persist: (text: string, encoding: string, width: number | null) => void
}): { schedule(src: string): void } {
  const {
    client,
    results,
    language: languageNow,
    currying: curryingNow,
    encoding: encodingNow,
    width: widthNow,
    clif: clifNow,
    clifSync,
    asm: asmNow,
    asmSync,
    persist,
  } = deps

  let timer: ReturnType<typeof setTimeout> | undefined

  /**
   * Debounce a compile of `src`, the source editor's current text.
   *
   * `supersede()` IS CALLED SYNCHRONOUSLY HERE, AT DISPATCH, BEFORE THE `setTimeout` — NOT INSIDE IT,
   * AND NOT ON THE TRAILING EDGE OF THE DEBOUNCE. With the generation bump inside the timeout (or later
   * still, in `request`), the PREVIOUS generation would stay current for the whole debounce window and
   * often longer — a `setTimeout` competes with the worker's own frame recording and can be starved for
   * seconds, so a stale `result` could land and flip `results.dataset.state` back to `'idle'` for a
   * program the user had already replaced. Browser tests poll exactly that flag (`app.test.ts`'s
   * `settled`) to mean "the program I just dispatched has finished", and would resolve against the
   * SUPERSEDED program instead. Claiming the generation here, before the timer is even armed, closes
   * that window at the instant of dispatch rather than at the end of it. See `SessionClient.supersede`.
   */
  const schedule = (src: string) => {
    clearTimeout(timer)
    results.dataset.state = 'running'
    // A compile repaints the panes: `client.supersede()` below notifies the client's `onSupersede`
    // callback, which is `() => draw()`, so a claimed generation reaches the panes synchronously on
    // every dispatch. The program's own frames arrive through `replies.ts` and drive their own.
    // SUPERSEDE NOW, POST LATER. The generation is claimed synchronously so the previous run's
    // replies stop being current at the instant of dispatch; `request` drops the post if another
    // keystroke claimed a newer one during the debounce. See `SessionClient.supersede`.
    const gen = client.supersede()
    clifSync.scheduled()
    asmSync?.scheduled()
    timer = setTimeout(() => {
      const encoding = encodingNow()
      const width = widthNow()
      const clif = clifNow()
      const asm = asmNow?.() ?? null
      client.request(gen, src, encoding, width, clif, asm, languageNow(), curryingNow())
      clifSync.ran(clif)
      asmSync?.ran(asm)
      // **THE PROGRAM IS STORED WHERE IT IS POSTED — Plan 7 part 6a spec §4.3.** A keystroke, an encoding or width change, a
      // picked example and the start-up program all arrive here, so this is the one write site and there is one write
      // per pause. A keystroke in the last `DEBOUNCE_MS` before the tab closes is not stored.
      persist(src, encoding, width)
    }, DEBOUNCE_MS)
  }

  return { schedule }
}
