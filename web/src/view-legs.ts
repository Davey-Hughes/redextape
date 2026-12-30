import { asmTargetOfKey, LAMBDA_KEY, type LegKey, legOfKey, rxmKeyOf } from './flag-keys'
import { isStepperLeg, LEGS } from './legs'
import type { LinkIndex } from './link'
import type { PaneEntry, ViewKind } from './panes'
import { type Leg, type LegFrame, type LegWant, legBudget, type McTarget, type RunReply } from './protocol'
import type { ResultEntry } from './readout'
import {
  emptyRing,
  isLegHeld,
  type LegAvailability,
  type LegState,
  onToStop,
  type PaneSlot,
  type PressAhead,
  rewindLeg,
  type Session,
  startRun,
  stopsOf,
  toEndAhead,
} from './sessions'
import type { LinkPositions } from './share-positions'

/**
 * How long a view at rest waits for its new run to be recorded whole before it shows it part recorded. Shown from its
 * first step, a short run would draw its step buttons off and then on.
 */
export const SETTLE_MS = 250

/** One view's wish: `id` is its leaf, or 'rxm' or 'tm' for the run the results line always has. */
export type ViewWant = { readonly id: string; readonly kind: ViewKind; readonly key: LegKey; readonly flags: string }

/** The runs a compile is to build, and the budget of each and of λ's (`legBudget`). */
export type CompileWants = { readonly legs: readonly LegWant[]; readonly budget: number }

/** A package that some legs are built with: clif's, llvm's, or the asm one of a target. */
export type LegPackage = 'clif' | 'llvm' | McTarget

/** The package that each load reply but `asm-load`, which names its own, speaks for. */
const LOADS = { 'clif-load': 'clif', 'llvm-load': 'llvm' } as const

/** Whether `key`'s leg is built with `of`'s package. */
const builtWith = (key: LegKey, of: LegPackage): boolean =>
  of === 'clif' || of === 'llvm' ? legOfKey(key) === of : asmTargetOfKey(key) === of

export type ViewLegs = {
  /**
   * What a compile asks for: each distinct key once, in the results line's order, then the runs the views on screen
   * are still to leave, without which an edit would blank those views. Creates the page's legs for them, and gives
   * every leg the budget (`LegState.budget`), so it is to be called for a compile about to be posted.
   */
  compileWants(): CompileWants
  /** After the wants, the tree or a compile changed: ask for what is missing, move what is ready, drop what is unused. */
  reconcile(): void
  /** After `replies.ts` stored `reply`. */
  heard(reply: RunReply): void
  /**
   * Ask again, under a raised epoch, for each leg that `of`'s package builds and whose load failed, and for no other.
   */
  retry(of: LegPackage): void
  /**
   * The runs the results line has an entry for, `has` saying which the program's result counts: by leg in `LEGS`'
   * order, then by view, each once. The line's own two wants have one only while no view on screen wants a run of their
   * leg. **A VIEW WHOSE RUN IS NOT COUNTED YET KEEPS ITS LAST ENTRY**: gone and back, it would move the views. For the
   * same reason a view let go while a compile is awaited leaves its entry until the `result`. **AND A CALL SETS WHAT
   * THE LAST ONES ARE**, for the next call, so `has` is to speak for the result that the page is about to show.
   */
  entries(has: (key: LegKey) => boolean): readonly ResultEntry[]
  /** The run `slot`'s view is to show, which is another than `slot.key` while that view is to leave the one it shows. */
  nextOf(slot: PaneSlot<Leg>): LegKey
  /**
   * A step control of `slot`'s view was pressed, and nothing done about it yet. If the view waits for a run that has
   * its first frames, it goes there now, so that the press is of the run chosen and not lost with the one left. **IT
   * GOES ALONE**: another view that waits for that run is still at rest.
   */
  pressed(slot: PaneSlot<Leg>): void
}

/**
 * Each leg `wants` names, once, in the results line's order: by leg, then as the wants come. **NOT λ'S**, which every
 * compile builds unasked.
 */
function legsOf(wants: readonly ViewWant[]): Map<LegKey, LegWant> {
  const legs = new Map<LegKey, LegWant>()
  for (const view of LEGS) {
    if (view === 'lambda') continue
    for (const { kind, key, flags } of wants) {
      if (kind === view && !legs.has(key)) legs.set(key, { view, flags })
    }
  }
  return legs
}

/** Whether `key`'s leg has given its views nothing yet: no step, no program, and no reason for having none. */
export function isBlank(session: Session, key: LegKey): boolean {
  const leg = session.legs.get(key)
  return leg === undefined || (leg.hist.length === 0 && leg.status.reason === '' && session.programOf(key) === null)
}

/** Whether `key`'s leg has said that no steps will come: a refusal, or an arm64 listing. */
function cannotRun(session: Session, key: LegKey): boolean {
  const status = session.legs.get(key)?.status
  if (status === undefined || status.available) return false
  return status.reason !== '' || session.programOf(key) !== null
}

/**
 * The page's legs as its views want them: which the worker is asked for, when a view goes from its old run to its new
 * one, and which are dropped. **A VIEW KEEPS ITS OLD RUN UNTIL THE NEW ONE CAN TAKE ITS PLACE** (`ready`), so a change
 * of flags draws nothing in between.
 */
export function createViewLegs(deps: {
  readonly session: Session
  readonly wants: () => readonly ViewWant[]
  /** The views of the arrangement on screen. One parked in another arrangement keeps no leg. */
  readonly shown: () => readonly PaneEntry<ViewKind>[]
  readonly links: () => LinkIndex | null
  /** Where the step a link was taking a leg to waits while the leg is off the page. */
  readonly linkSteps: () => Pick<LinkPositions, 'keep' | 'take'>
  /**
   * Start a leg that is not playing, by the stops of `by`'s view. **IT DRAWS NOTHING**: the view still has its old
   * program until `moved`.
   */
  readonly play: (leg: LegState<LegFrame[Leg]>, by: PaneSlot<Leg>) => void
  /** Post the program's heads at once, which a run's start does (`startRun`). */
  readonly heads: () => void
  /** `views` moved: bring their panes and the page up to date. */
  readonly moved: (views: readonly PaneEntry<ViewKind>[]) => void
}): ViewLegs {
  const { session, wants, shown, links, linkSteps, play, heads, moved } = deps
  /** What the worker's live session was asked for, or `null` while it has no session. */
  let asked: Map<LegKey, LegWant> | null = null
  /** What the last compile posted carries, which its answer makes `asked`. */
  let compiling: ReadonlyMap<LegKey, LegWant> = new Map()
  /**
   * The legs asked for beside a program already on screen, until each is recorded whole, its timer, set at its first
   * frame, runs out, or a press has taken the last view that waits for it there. **A COMPILE PUTS NO LEG HERE**: the
   * old runs of the views of one it is first to ask for go with the old program, so those views take the new one's
   * first frame, as an edit has every view do.
   */
  const waiting = new Map<LegKey, ReturnType<typeof setTimeout> | null>()
  /** The stepper legs whose package failed to load, whose views are to say so. */
  const unloaded = new Set<LegKey>()
  /**
   * What each leg that the worker was told to drop since the last compile was at. Asked for again, it starts at a higher
   * epoch, so that what the worker posted before it heard the drop is not taken for the new run's, and a view back on it
   * says at once what it said: that it runs, or why it cannot.
   */
  const spent = new Map<LegKey, { readonly epoch: number; readonly gen: number; readonly status: LegAvailability }>()
  /**
   * The runs to be left whose rows are on screen with no step of this program: held across an edit, or emptied by a
   * rewind. Each is kept with what it was asked for. **THE WORKER NO LONGER RECORDS THEM**: their first steps would come
   * on screen between those rows and the run chosen.
   */
  const frozen = new Map<LegKey, LegWant>()
  /**
   * The entries last given, each under the want it is for. **BY LEG TOO**, since a view keeps its id as its kind changes:
   * the entry kept for the run it had would else take the place of its new run's.
   */
  let line: ReadonlyMap<Leg, ReadonlyMap<string, ResultEntry>> = new Map()
  /** The generation of the last `result`, whose program `line` is of. */
  let resultGen = 0
  /** The runs in `line` that the last compile's answer let go: their entries stay until its `result`. */
  let outlived: ReadonlySet<LegKey> = new Set()

  const lambdaStatus = (): LegAvailability => ({
    ...(session.legs.get(LAMBDA_KEY)?.status ?? { available: false, reason: '' }),
  })

  /**
   * The budget of a run asked for now: its share among λ and the runs wanted. **A RUN THAT A VIEW HAS STILL TO LEAVE IS
   * NOT COUNTED**, though a compile records it too: a view that changes its flags would else have every run record less
   * until the edit after.
   */
  const share = (): number => legBudget(1 + legsOf(wants()).size)

  const stopWait = (key: LegKey): void => {
    clearTimeout(waiting.get(key) ?? undefined)
    waiting.delete(key)
  }
  const startWait = (key: LegKey): void => {
    stopWait(key)
    waiting.set(key, null)
  }

  /** Whether `key`'s run has its first frames, and they are of this program. */
  const begun = (key: LegKey): boolean => {
    const leg = session.legs.get(key)
    return leg !== undefined && leg.hist.length > 0 && !isLegHeld(leg)
  }

  /** End the wait for each leg now recorded whole, and start the timer of each that has its first frame. */
  const watch = (): void => {
    for (const [key, timer] of waiting) {
      if (!begun(key)) continue
      if (session.leg(key).done !== null) stopWait(key)
      else if (timer === null) {
        const late = setTimeout(() => endWait(key), SETTLE_MS)
        waiting.set(key, late)
      }
    }
  }

  /** Take each view that waits for `key`'s run to it as it is, part recorded. */
  const endWait = (key: LegKey): void => {
    // The frames are the old program's: the compile's answer starts the wait again.
    if (session.client.awaitingRun) return
    stopWait(key)
    settle()
  }

  /** Have `key`'s leg go on from the one dropped (`spent`), and say whether there was one. */
  const recall = (key: LegKey): boolean => {
    const before = spent.get(key)
    if (before === undefined) return false
    const leg = session.ensureLeg(key)
    leg.epoch = Math.max(leg.epoch, before.epoch + 1)
    // Why it cannot run is for the views on it alone: to another, that would be the answer it waits for (`cannotRun`).
    if (isBlank(session, key) && (before.status.available || shown().some(({ slot }) => slot.key === key))) {
      leg.status = before.status
      leg.gen = before.gen
    }
    return true
  }

  const ask = (key: LegKey, want: LegWant): void => {
    const leg = session.ensureLeg(key)
    const again = recall(key)
    // Until it has a listing it says of itself what the run on screen does. Its views may be on it before then: where
    // its package does not load, or where they are taken off the page and put back.
    const { view } = want
    const beside = shown().find(({ slot }) => slot.leg === view && slot.key !== key)
    const left = beside === undefined ? undefined : session.legs.get(beside.slot.key)
    if (isStepperLeg(view) && left !== undefined && isBlank(session, key)) {
      leg.status = { available: left.status.available, reason: '' }
      leg.gen = left.gen
    }
    // Held empty, so that its listing waits for its first step and a view already on it draws the two at once.
    if (view === 'clif' || view === 'llvm') leg.hold = { rewinding: leg.hist.length === 0 && again }
    // An asm listing does not wait. Above the epoch a compile records at, its view says `step 0 …`, not `not run`.
    if (view === 'asm') leg.epoch = Math.max(leg.epoch, 1)
    const step = linkSteps().take(key)
    if (step !== undefined) leg.pending = step
    asked?.set(key, want)
    unloaded.delete(key)
    frozen.delete(key)
    startWait(key)
    leg.budget = share()
    // No reply empties an asm ring that holds nothing before the run's first frames come. A ring with the rows of an
    // old program is emptied as they do.
    if (leg.hist.length === 0) emptyRing(leg)
    session.client.ensureLeg(want, leg.epoch, leg.budget)
  }

  /** `ask` again for each leg `of` names whose package failed to load. */
  const askAgain = (of: (key: LegKey) => boolean): void => {
    if (session.client.awaitingRun) return
    for (const key of [...unloaded].filter(of)) {
      const want = asked?.get(key)
      if (want === undefined) continue
      rewindLeg(session.ensureLeg(key))
      ask(key, want)
    }
  }

  const drop = (key: LegKey): void => {
    const { epoch, gen, status, pending } = session.leg(key)
    if (pending !== undefined) linkSteps().keep(key, pending)
    session.dropLeg(key)
    stopWait(key)
    unloaded.delete(key)
    frozen.delete(key)
    if (asked?.delete(key)) {
      spent.set(key, { epoch, gen, status })
      session.client.dropLeg(key)
    }
    const rxmKey = rxmKeyOf(key)
    if (rxmKey === null) links()?.deleteTmOwner(key)
    else if (![...session.legs.keys()].some((k) => rxmKeyOf(k) === rxmKey)) links()?.deleteRxmOwner(rxmKey)
  }

  /** Drop every leg no want names and no view on screen shows. */
  const collect = (): void => {
    const used = new Set([LAMBDA_KEY, ...wants().map((w) => w.key), ...shown().map((p) => p.slot.key)])
    for (const key of [...session.legs.keys()]) if (!used.has(key)) drop(key)
  }

  /** Whether `slot`'s view stands still on a step of its run: that does not play, and no `⏭` waits in the view. */
  const atRest = (slot: PaneSlot<Leg>): boolean => {
    const leg = session.leg(slot.key)
    return begun(slot.key) && leg.status.available && !leg.playing && !toEndAhead(leg, slot)
  }

  /**
   * Whether `view` may leave its run for `key`'s, `now` where a press in it ends its wait. **ONLY A VIEW AT REST WAITS
   * OUT `waiting`**, which is there so that its step buttons are not drawn off and then on. One that is moving, or that
   * has no step to stand on (an arm64 listing, a refusal, the rows of the program before), goes at the first frames of
   * `key`'s run. `⏵` is on in every view of a run, so those that leave a playing one together arrive together.
   */
  const ready = (view: PaneEntry<ViewKind>, key: LegKey, now: boolean): boolean => {
    if (cannotRun(session, key) || unloaded.has(key)) return true
    // With nothing of its own on screen yet, a view has no old run to keep.
    if (isBlank(session, view.slot.key)) return true
    if (waiting.has(key)) return begun(key) && (now || !atRest(view.slot))
    return (session.legs.get(key)?.hist.length ?? 0) > 0
  }

  /**
   * Have `key`'s run go on as `button` had the one a view left for it, by the stops of `by`'s view, unless a button is
   * on in it already.
   */
  const goOn = (key: LegKey, button: '⏵' | '⏭', by: PaneSlot<Leg>): void => {
    const leg = session.legs.get(key)
    if (leg === undefined || !leg.status.available || isBlank(session, key) || leg.playing || leg.running) return
    if (button === '⏵') play(leg, by)
    else if (leg.done !== null || !startRun(leg, key, session.client, null, heads)) leg.hist.toNewest(stopsOf(by))
  }

  /**
   * Each view on screen, by its slot, and the run it is to show, which is the one it shows where it is to stay, or where
   * its leaf has another kind by now and it is about to be replaced. `buttons` is whether it has step buttons till
   * then: one that leaves its run for an arm64 listing has none.
   */
  const bound = (): { readonly slot: PaneSlot<Leg>; readonly next: LegKey; readonly buttons: boolean }[] => {
    const to = new Map(wants().map((w) => [w.id, w]))
    return shown().map(({ id, kind, slot }) => {
      const want = to.get(id)
      const next = want?.kind === kind ? want.key : slot.key
      return { slot, next, buttons: next === slot.key || asmTargetOfKey(next) !== 'arm64' }
    })
  }
  const nextOf = (slot: PaneSlot<Leg>): LegKey => bound().find((view) => view.slot === slot)?.next ?? slot.key
  /** The slots of the views that are to stay on the run they show. */
  const staying = (): PaneSlot<Leg>[] => bound().flatMap(({ slot, next }) => (next === slot.key ? [slot] : []))

  /**
   * End each run on screen, `⏭`'s or one to a link's step, that every view of it is to leave: **IT WAS ASKED FOR IN THAT
   * RUN**, where a `⏭` pressed from here on is for the run chosen (`LegState.pressedAhead`). The leg keeps `pending`,
   * so its step line goes on saying where a link was taking it: said no longer at the press, the line could re-wrap and
   * move the rows before the view changes. **EVERY VIEW OF THE RUN SAYS WHETHER THE HEAD MAY REST WHERE IT ENDS**
   * (`onToStop`), since they leave it together and one of them may go over the setup it is in.
   */
  const endRuns = (): void => {
    const kept = new Set(staying().map(({ key }) => key))
    const ended = new Set<LegKey>()
    for (const { slot } of shown()) {
      const leg = session.legs.get(slot.key)
      if (leg === undefined) continue
      if (!ended.has(slot.key)) {
        if (!leg.running || leg.gen !== session.client.gen || kept.has(slot.key)) continue
        session.client.stop(slot.key, leg.epoch)
        leg.running = false
        leg.hist.follow(false)
        ended.add(slot.key)
      }
      onToStop(leg, slot)
    }
  }

  /**
   * Take back what was pressed ahead in each view that leaves its run for an arm64 listing, and the `⏵` of a run that
   * every view of it leaves so: until that listing comes, such a view has no button to take either back with. **ANY
   * OTHER VIEW HAS ITS BUTTONS**, one that leaves for a run that steps too, and that run is to go on as this one does.
   */
  const endPresses = (): void => {
    const views = bound()
    const kept = new Set(views.flatMap(({ slot, buttons }) => (buttons ? [slot.key] : [])))
    for (const { slot, buttons } of views) {
      const leg = session.legs.get(slot.key)
      if (leg === undefined || buttons) continue
      if (!kept.has(slot.key)) leg.playing = false
      leg.pressedAhead.delete(slot)
    }
  }

  /** Forget what was pressed ahead in a view no longer on screen, which would have a leg go on once it is back. */
  const forgetWaits = (): void => {
    const slots = new Set(shown().map(({ slot }) => slot))
    for (const leg of session.legs.values()) {
      for (const slot of leg.pressedAhead.keys()) if (!slots.has(slot)) leg.pressedAhead.delete(slot)
    }
  }

  /**
   * Have a `⏭` pressed while `view` waited run the leg it shows, which it is to stay on after all. A `⏵` plays that one
   * already.
   */
  const stay = ({ slot }: PaneEntry<ViewKind>): void => {
    const leg = session.legs.get(slot.key)
    const press = leg?.pressedAhead.get(slot)
    leg?.pressedAhead.delete(slot)
    if (press?.button === '⏭') goOn(slot.key, '⏭', slot)
  }

  /**
   * Point each view whose new run is ready at it, have that run go on as the old one did, and drop what is left.
   * `pressed` is the slot of the view, if any, whose wait a press ends.
   */
  const settle = (pressed?: PaneSlot<Leg>): void => {
    // The answer keeps only the runs the compile carries, and a view moved to another would go blank.
    if (session.client.awaitingRun) return
    const byView = new Map(wants().map((w) => [w.id, w]))
    const views = shown()
    /** The runs of views that have step buttons. */
    const onScreen = new Set(bound().flatMap(({ slot, buttons }) => (buttons ? [slot.key] : [])))
    const goingOn = new Map<LegKey, { readonly press: PressAhead; readonly by: PaneSlot<Leg> }>()
    const left = new Set<LegKey>()
    const going = views.flatMap((view): [PaneEntry<ViewKind>, LegKey][] => {
      const want = byView.get(view.id)
      if (want === undefined || want.kind !== view.kind) return []
      if (want.key === view.slot.key) stay(view)
      if (want.key === view.slot.key || !asked?.has(want.key)) return []
      return ready(view, want.key, view.slot === pressed) ? [[view, want.key]] : []
    })
    if (going.length === 0) return
    for (const [{ slot }, key] of going) {
      const from = session.legs.get(slot.key)
      // Not in a ring held across an edit, whose play ends with the old program.
      const playing = from?.playing === true && from.gen === session.client.gen
      let press = from?.pressedAhead.get(slot)
      from?.pressedAhead.delete(slot)
      // One pressed at the run's end had no play to keep it, but is not for a program compiled since.
      const atEnd = press?.atEnd === true && from?.gen === session.client.gen
      if (press?.button === '⏵' && !playing && !atEnd) press = undefined
      // A play the view merely brings gives way to any press, and starts no run already in a view with buttons: no one
      // touched that view. A press is for the run its view goes to, whoever else is on it.
      let by = slot
      if (press === undefined && playing && !onScreen.has(key)) {
        press = { button: '⏵', nth: 0 }
        // Views that move together take one play along, which stays that of the one that started it.
        const starter = going.find(([view, to]) => view.slot === from.playedBy && to === key)
        if (starter !== undefined) by = starter[0].slot
      }
      if (press !== undefined && press.nth >= (goingOn.get(key)?.press.nth ?? 0)) goingOn.set(key, { press, by })
      left.add(slot.key)
      slot.setKey(key)
    }
    for (const [key, { press, by }] of goingOn) goOn(key, press.button, by)
    for (const view of views) left.delete(view.slot.key)
    collect()
    // `⏵` went with the views, where the results line keeps the run too: left on, one press would drive two runs, and a
    // view back on this one would play though it was paused since.
    for (const key of left) {
      const leg = session.legs.get(key)
      if (leg !== undefined) leg.playing = false
    }
    // The views that went may have left one that waits for an arm64 listing alone on a run that plays.
    endPresses()
    moved(going.map(([view]) => view))
  }

  /** Stop recording each run on screen that no view is to show and that has no step of this program yet (`frozen`). */
  const freeze = (): void => {
    const wanted = new Set(wants().map((w) => w.key))
    for (const { slot } of shown()) {
      const leg = session.legs.get(slot.key)
      const want = asked?.get(slot.key)
      if (leg === undefined || want === undefined || wanted.has(slot.key) || isBlank(session, slot.key)) continue
      if (!isLegHeld(leg) && (leg.hist.length > 0 || !leg.status.available)) continue
      asked?.delete(slot.key)
      frozen.set(slot.key, want)
      const { epoch, gen, status } = leg
      spent.set(slot.key, { epoch, gen, status })
      // What the worker posted before it heard the drop is of this epoch.
      leg.epoch += 1
      session.client.dropLeg(slot.key)
    }
  }

  const reconcile = (): void => {
    // With no session there is nothing to ask for, and a view opened now is to say why, as λ's leg does.
    if (asked === null) for (const key of legsOf(wants()).keys()) session.ensureLeg(key).status = lambdaStatus()
    endPresses()
    if (session.client.awaitingRun) {
      // Nothing is asked for until the answer, and a view back on a run dropped says that it is recorded anew.
      for (const { slot } of shown()) if (isBlank(session, slot.key)) recall(slot.key)
      return
    }
    // Before anything is asked for, so that the worker frees what the views left before it builds more.
    collect()
    endRuns()
    forgetWaits()
    freeze()
    if (asked !== null) for (const [key, want] of legsOf(wants())) if (!asked.has(key)) ask(key, want)
    settle()
  }

  /** `entries`, as `line` holds them. */
  const entriesOf = (has: (key: LegKey) => boolean): Map<Leg, Map<string, ResultEntry>> => {
    const byLeg = new Map<Leg, Map<string, ResultEntry>>()
    const all = wants()
    const views = new Map(shown().map(({ id, slot }) => [id, slot.key]))
    for (const leg of LEGS) {
      if (leg === 'lambda') continue
      const named = all.filter(({ kind }) => kind === leg)
      const onScreen = named.filter(({ id }) => views.has(id))
      const lines = onScreen.length > 0 ? onScreen : named
      const wanted = new Set(lines.map(({ key }) => key))
      const last = [...(line.get(leg) ?? [])].filter(([, { key }]) => has(key))
      /** The entries of views that the page no longer has, or has with another kind. */
      const gone = last.filter(([id]) => !lines.some((want) => want.id === id))
      const next = lines.flatMap((want): [string, ResultEntry][] => {
        const shows = views.get(want.id) ?? want.key
        // A run that every view is to leave is counted no more: the next count in this place is of the run chosen.
        const key = wanted.has(shows) ? shows : want.key
        const asking = key === want.key ? want : (asked?.get(key) ?? frozen.get(key))
        if (has(key)) return [[want.id, { key, flags: asking?.flags ?? '' }]]
        // A stepper that threw, a listing for arm64 or a package that did not load: nothing will be counted.
        if (isStepperLeg(leg) && (cannotRun(session, key) || unloaded.has(key))) return []
        // Its own last, or that of a view it may have taken the place of.
        const kept = last.find(([id]) => id === want.id) ?? gone[0]
        return kept === undefined ? [] : [[want.id, kept[1]]]
      })
      // Where they stood, so that the line stays as it is.
      const place = (id: string): number => last.findIndex(([other]) => other === id)
      for (const [id, entry] of gone) {
        if (!session.client.awaitingRun && !outlived.has(entry.key)) continue
        const at = next.findIndex(([other]) => place(other) > place(id))
        next.splice(at < 0 ? next.length : at, 0, [id, entry])
      }
      const marked = next.map(([id, { key, flags }]): [string, ResultEntry] => [
        id,
        wanted.has(key) ? { key, flags } : { key, flags, left: true },
      ])
      byLeg.set(leg, new Map(marked))
    }
    return byLeg
  }

  /** The worker's session began, holding `held`, or ended. */
  const began = (held: Map<LegKey, LegWant> | null): void => {
    asked = held
    unloaded.clear()
    spent.clear()
    frozen.clear()
    for (const key of [...waiting.keys()]) {
      if (held?.has(key)) startWait(key)
      else stopWait(key)
    }
    watch()
    reconcile()
    const lined = [...line.values()].flatMap((entries) => [...entries.values()].map(({ key }) => key))
    outlived = new Set(lined.filter((key) => !session.legs.has(key)))
  }

  return {
    reconcile,
    compileWants: () => {
      const all = wants()
      const legs = legsOf(all)
      for (const { id, kind, slot } of shown()) {
        const held = asked?.get(slot.key) ?? frozen.get(slot.key)
        if (held === undefined || legs.has(slot.key)) continue
        const next = all.find((w) => w.id === id)?.key
        // The answer has the first step of a TM or rxm run, so a view of one it is first to ask for leaves at once, and
        // its old run would be built for nothing.
        if ((kind === 'tm' || kind === 'rxm') && next !== undefined && !asked?.has(next)) continue
        legs.set(slot.key, held)
      }
      for (const key of legs.keys()) session.ensureLeg(key)
      compiling = legs
      const budget = share()
      for (const leg of session.legs.values()) leg.budget = budget
      return { legs: [...legs.values()], budget }
    },
    heard: (reply) => {
      if (reply.kind === 'compiled') return began(new Map(compiling))
      if (reply.kind === 'no-session' || reply.kind === 'worker-error') return began(null)
      if (reply.kind === 'clif-load' || reply.kind === 'asm-load' || reply.kind === 'llvm-load') {
        const of = reply.kind === 'asm-load' ? reply.target : LOADS[reply.kind]
        const needs = (key: LegKey): boolean => builtWith(key, of)
        if (reply.state === 'failed') for (const key of asked?.keys() ?? []) if (needs(key)) unloaded.add(key)
        // Of the recorded legs alone: every pass says `ready`, while the listing of its own leg is still to come.
        if (reply.state === 'ready') askAgain(needs)
      }
      if (reply.kind === 'result' && reply.gen !== resultGen) {
        resultGen = reply.gen
        // Of the program before, some of whose runs this result counts though no view is to show them.
        line = new Map()
        outlived = new Set()
      }
      watch()
      settle()
    },
    retry: (of) => askAgain((key) => builtWith(key, of)),
    entries: (has) => {
      line = entriesOf(has)
      const all = [...line.values()].flatMap((entries) => [...entries.values()])
      return all.filter(({ key }, i) => all.findIndex((entry) => entry.key === key) === i)
    },
    nextOf,
    pressed: (slot) => {
      const key = nextOf(slot)
      if (key === slot.key || !waiting.has(key) || !begun(key)) return
      settle(slot)
      if (!bound().some((view) => view.next === key && view.slot.key !== key)) stopWait(key)
    },
  }
}
