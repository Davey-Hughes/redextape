import type { LegKey } from './flag-keys'
import type { Currying, LanguageId } from './lsp-protocol'
import type { LegWant } from './protocol'
import type { SessionClient } from './session-client'

/**
 * Milliseconds to wait after the last keystroke before posting a compile. The comments on `schedule`'s
 * body below have the load-bearing detail.
 */
export const DEBOUNCE_MS = 300

/**
 * `schedule` and its debounce timer. See `schedule`'s own doc below for what it does; this one is only about the
 * dependencies. A compile is a `supersede` and a `request` against the program's client, each told to the leg syncs,
 * and nothing more.
 *
 * **THE LANGUAGE, THE CURRYING, AND `legs` ARE THUNKS, READ AT EACH POST**: each is the program's, which `main.ts`
 * holds and a pick, a link or a view's gesture changes, and a change made during the debounce must reach the post it
 * delays. The gesture itself calls `schedule` (`main.ts`'s `chooseEncoding`), so this factory listens to nothing.
 */
export function createCompile(deps: {
  client: SessionClient
  results: HTMLElement
  /** The language the source is written in, read at each post. */
  language: () => LanguageId
  /** How an rxML program's functions take their arguments, read at each post. */
  currying: () => Currying
  /** The view legs to compile for this post, each under its key, read at each post. */
  legs: () => ReadonlyMap<LegKey, LegWant>
  /** Told that a run is scheduled, then what it carried, so no follow-up `ensure-leg`/`drop-leg` precedes its reply. */
  syncs?: readonly {
    scheduled(): void
    ran(legs: ReadonlyMap<LegKey, LegWant>): void
  }[]
  /**
   * Store the program as it is posted: its text, beside which the page stores its own pins. **NOT WHAT `legs`
   * CARRIED**, which names no CLIF or asm listing while no view shows one: the program's listings are the page's to
   * store.
   */
  persist: (text: string) => void
}): { schedule(src: string): void } {
  const { client, results, language: languageNow, currying: curryingNow, legs: legsNow, syncs = [], persist } = deps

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
    for (const sync of syncs) sync.scheduled()
    timer = setTimeout(() => {
      const legs = legsNow()
      client.request(gen, src, [...legs.values()], languageNow(), curryingNow())
      for (const sync of syncs) sync.ran(legs)
      // **THE PROGRAM IS STORED WHERE IT IS POSTED — Plan 7 part 6a spec §4.3.** A keystroke, an encoding or width
      // change, a picked example and the start-up program all arrive here, so this is the one write site and there is
      // one write per pause. A keystroke in the last `DEBOUNCE_MS` before the tab closes is not stored.
      persist(src)
    }, DEBOUNCE_MS)
  }

  return { schedule }
}
