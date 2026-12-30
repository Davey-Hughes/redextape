import { canRecordFurther } from './controls'
import type { FlagsPort } from './flags-box'
import type { LinkWiring } from './link-wiring'
import { isLinkedLeg, LINKED } from './linked-legs'
import type { PaneEvents } from './pane-chrome'
import type { LeafId, ViewKind } from './panes'
import { createPlayer } from './player'
import type { Leg, LegFrame } from './protocol'
import type { SessionClient } from './session-client'
import {
  isLegHeld,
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
import type { Speed } from './workspace'

/**
 * `play`, WHICH HANDS A LEG TO THE PLAYER THAT WALKS RECORDED FRAMES, AND `events`, THE PER-PANE CLICK HANDLERS. See
 * the doc comment on each below for what it does; this one is only about the dependencies.
 *
 * `draw` AND `linkWiring` ARE BOTH THUNKS, AND BOTH ARE FORCED RATHER THAN STYLISTIC. `events(...)` builds the click
 * handlers every pane is CONSTRUCTED with, so `transport` has to exist before any pane does — but `linkWiring`
 * (`link-wiring.ts`) takes `main.ts`'s `panes` as a value, built after this factory runs, and `draw` (`draw.ts`) takes
 * `linkWiring` as one, so neither has been built yet when `transport` is. `main.ts` declares `let draw: () => void` and
 * `let linkWiring: LinkWiring` and assigns both after this factory runs — a value parameter for either would capture
 * `undefined` forever. Same shape `link-wiring.ts` already uses for `draw` and `draw.ts` already uses for `view`,
 * applied one step earlier in construction.
 *
 * Because `linkWiring().index` is a fresh call each time it appears, TypeScript cannot narrow a null check on one
 * occurrence across to the next — the handlers below that read it each call `linkWiring()` once, at the top, and
 * narrow on the result instead of narrowing on repeated calls.
 */
export function createTransport(deps: {
  session: Session
  draw: () => void
  /** The workspace's speed, in steps a second — read by the player on every frame. */
  speed: () => Speed
  /** Set the workspace's one speed — `main.ts` writes the workspace and draws. */
  setSpeed: (s: Speed) => void
  /** A view's own compile flags; `undefined` for a kind that has none of its own, whose views have no flags box. */
  viewFlags?: (leaf: LeafId, kind: ViewKind) => FlagsPort | undefined
  /** The page's `pkg-clif` load, handed to every view as `speed` is, for a CLIF view to say. */
  clifLoad?: NonNullable<PaneEvents['clifLoad']>
  asmIntent?: NonNullable<PaneEvents['asmIntent']>
  /** The asm package load of one view's own target, for that view to say and ask for again. */
  asmLoad?: (leaf: LeafId) => NonNullable<PaneEvents['asmLoad']>
  /** The `pkg-llvm` load, for an llvm view to say and ask for again, as `clifLoad` is `pkg-clif`'s. */
  llvmLoad?: NonNullable<PaneEvents['llvmLoad']>
  /** Whether `slot`'s view waits to go to another run than the one it shows (`view-legs.ts`). */
  leaving?: (slot: PaneSlot<Leg>) => boolean
  /** Told of each press of a step control in `slot`'s view, before it acts: it may point the slot at another run. */
  pressed: (slot: PaneSlot<Leg>) => void
  linkWiring: () => LinkWiring
  /** Post the program's heads at once (`head-report.ts`'s `now`), which a run's start does (`startRun`). */
  heads: () => void
}): {
  play<K extends Leg>(leg: LegState<LegFrame[K]>, by: PaneSlot<K>): void
  /** `play` without its draw, for a caller that starts a leg before the page is ready to be drawn. */
  toggle<K extends Leg>(leg: LegState<LegFrame[K]>, by: PaneSlot<K>): void
  events<K extends Leg>(slot: PaneSlot<K>, leaf: LeafId): Omit<PaneEvents, 'pick'>
} {
  const { session, draw, linkWiring } = deps
  const player = createPlayer({ speed: deps.speed, draw })

  /** Take back each `⏵` pressed ahead on `leg`. */
  const dropPlaysAhead = (leg: LegState<unknown>): void => {
    for (const [slot, { button }] of leg.pressedAhead) if (button === '⏵') leg.pressedAhead.delete(slot)
  }

  /**
   * Start `leg` playing by the stops of `by`'s view, or stop it. **EVERY PLAY STARTS HERE, AND TAKES BACK EACH `⏵`
   * PRESSED AHEAD**: one is for the play it began, and left from a play that is over it would count in the next.
   */
  const toggle = <K extends Leg>(leg: LegState<LegFrame[K]>, by: PaneSlot<K>): void => {
    dropPlaysAhead(leg)
    if (!leg.playing) leg.playedBy = by
    const stops = stopsOf(by)
    player.toggle(leg, () => leg.hist.forward(stops))
  }

  /** How often `⏵` or `⏭` was pressed ahead on this page (`PressAhead.nth`). */
  let presses = 0
  /** Note `button`, pressed in `slot`'s view, for the run that view is about to go to. */
  const pressAhead = (slot: PaneSlot<Leg>, leg: LegState<unknown>, button: PressAhead['button']): void => {
    presses += 1
    // As `player.ts` ends a play: not while a next step is to come, nor on a run a raised cap carries past.
    const ended = leg.done !== null && leg.done !== 'capped'
    leg.pressedAhead.set(slot, { button, nth: presses, atEnd: ended && leg.hist.currentStep === leg.hist.newestStep })
  }
  /** Whether `slot`'s view is about to leave the run it shows. */
  const leaving = (slot: PaneSlot<Leg>): boolean => deps.leaving?.(slot) === true

  /**
   * Start or stop `leg` playing — playback is `player.ts`'s one animation-frame loop, which walks
   * recorded frames and holds or stops at the frontier, never asking the worker for more. **A START STOPS FOLLOWING**,
   * so that the frames arriving do not carry the head past the speed it plays at.
   *
   * **IT DRAWS, BECAUSE THE PLAYER ONLY DRAWS WHEN A STEP IS TAKEN.** The play button shows `⏸` from
   * `LegState.playing`, and the first step at 8/s is ~125 ms away (a full second at 1/s); a pause on a
   * stop takes none, so without this the button would go on saying `pause` after the click that paused it.
   */
  const play = <K extends Leg>(leg: LegState<LegFrame[K]>, by: PaneSlot<K>) => {
    if (leg.playing) {
      toggle(leg, by)
      // **`⏸` LEAVES NO VIEW INSIDE A SETUP IT GOES OVER**: the play may be another view's, or this one's from before its
      // setting changed, or have taken no step yet from the place a link left.
      const { current } = leg.hist
      if (current !== undefined && !by.stopsAt(current)) onward(by, leg)
    } else {
      leg.hist.follow(false)
      // For a recompile that ends the play first, which takes a head that is owed a step back to a stop (`resetLegs`).
      onToStop(leg, by)
      toggle(leg, by)
    }
    draw()
  }

  /**
   * Take the head to the next stop of `slot`'s view, or **OWE THE LEG THAT STEP AT THE FRONTIER** (`History.awaitStep`),
   * where a next step is to come: on a run still recording, or past an end it can record further from, which this asks
   * the worker for as `[continue]` does. `canRecordFurther` is `controls.ts`'s call, not re-derived here — see its doc
   * comment. Following stops first, so that the frames after that step leave the head on it.
   *
   * **ON A HELD RING IT ASKS FOR NOTHING**, as `restart` says, but owes the step where `done` is `null`, so that `▶`
   * waits through the hold; the hold's first frames empty the ring and drop it.
   */
  const onward = <K extends Leg>(slot: PaneSlot<K>, leg: LegState<LegFrame[K]>): void => {
    const { client } = session
    const stops = stopsOf(slot)
    if (leg.hist.forward(stops)) return
    const asks = !still(slot, leg) && canRecordFurther(leg.done, client.awaitingRun)
    if (asks) client.extend(slot.key, leg.epoch)
    if (leg.done !== null && !asks) return
    leg.hist.follow(false)
    leg.hist.awaitStep(stops)
  }

  /**
   * End `⏭`'s run on `leg`, or its wait in `slot`'s view, before a step gesture moves the head (hidden-recording spec
   * §6): the ring stops following, and a `stop` goes to the worker while it holds the leg's recording, as `restart`
   * says when; after a recompile the new generation's build ended the run.
   */
  const endRun = (slot: PaneSlot<Leg>, leg: LegState<unknown>, client: SessionClient): void => {
    if (leg.running && leg.gen === client.gen) client.stop(slot.key, leg.epoch)
    const waits = toEndAhead(leg, slot)
    if (leg.running || waits) leg.hist.follow(false)
    leg.running = false
    if (waits) leg.pressedAhead.delete(slot)
  }

  /**
   * Whether `slot`'s leg is to be asked for nothing: its ring is held (`LegHold`), whose frames are of the
   * last program's run, or its view is about to leave it, and what it was asked for would come on screen just before.
   */
  const still = (slot: PaneSlot<Leg>, leg: LegState<unknown>): boolean => isLegHeld(leg) || leaving(slot)

  /**
   * `◀`, `▶` and `⏭` stop `⏵` on the leg they move (spec §6); `↺` leaves it playing on from step 0. A `⏵` pressed ahead
   * goes too where nothing plays, since one pressed at the run's end outlasts its play.
   */
  const pause = (leg: LegState<unknown>): void => {
    dropPlaysAhead(leg)
    if (leg.playing) player.toggle(leg)
  }

  /**
   * The leg a step-control gesture acts on, taken from any shared link's position it was pending towards — Plan 7 part
   * 6a spec §5.4: a user stepping, playing, restarting or continuing a leg has taken it from the link, and the link
   * neither moves it nor runs it towards that step. **EVERY GESTURE THAT ACTS ON THE LEG TAKES IT HERE, THE STEP BAR'S
   * TOO**, and reads the slot's key only after it, since `pressed` can change that. A `⏵` or `⏭` that did all it is to
   * do before this (`joined`, a wait taken back) acts on none, and leaves the link's step.
   */
  const taken = <K extends Leg>(slot: PaneSlot<K>): LegState<LegFrame[K]> => {
    deps.pressed(slot)
    const leg = slot.resolve(session)
    delete leg.pending
    return leg
  }

  /**
   * Whether `⏵` or `⏭`, just pressed in `slot`'s view, did all it is to do by taking the view to the run it waited for:
   * **THE PRESS SAYS TO GO ON THERE**, where that run plays or runs already, for another view or to a link's step, and
   * acted on as a press of its own it would pause or stop it. **ASKED BEFORE `taken`**, which takes the link's step
   * away.
   */
  const joined = (slot: PaneSlot<Leg>): boolean => {
    const left = slot.key
    deps.pressed(slot)
    const { playing, running } = slot.resolve(session)
    return slot.key !== left && (playing || running)
  }

  /**
   * A linked view's row click, under the `PaneEvents` member its `LINKED` entry names (`linkState` for TM, `linkInstr`
   * for the others), and OMITTED ENTIRELY ON THE λ LEG, not set to `undefined` — both members are optional under
   * `exactOptionalPropertyTypes`, which distinguishes "absent" from "present and undefined". The λ pane has no rows to
   * click. What a row links is the entry's `click.link`: an rxm instruction by its owner (Plan 7 part 5 spec §6.6),
   * where one `defunc` minted has none and `linkInstr` says so on the status line; a TM state by its node.
   *
   * DECIDED FROM THE SLOT'S LEG, ONCE, AT CONSTRUCTION — not per click like `events`' other handlers, and sound for
   * two reasons. Which handlers a pane HAS is a fact about the pane's shape (the λ pane has no δ-table to click), and
   * `events`' object is built once and then held by the pane for the life of the page, so there is no later moment at
   * which a spread could take effect anyway. The second reason is `PaneSlot`'s: a slot's leg cannot change, so a fact
   * decided from it at construction cannot go stale.
   */
  const linkedRowClick = (slot: PaneSlot<Leg>, leaf: LeafId): Pick<PaneEvents, 'linkInstr' | 'linkState'> => {
    if (!isLinkedLeg(slot.leg)) return {}
    const { click } = LINKED[slot.leg]
    return {
      [click.event]: (row: number | null) => {
        const state = slot.resolve(session)
        if (isLegHeld(state) && state.gen !== session.client.gen) return
        click.link(linkWiring(), row, { leaf, from: slot.key })
      },
    }
  }

  const ownFlags = (leaf: LeafId, kind: ViewKind): Pick<PaneEvents, 'flags'> => {
    const flags = deps.viewFlags?.(leaf, kind)
    return flags === undefined ? {} : { flags }
  }

  /**
   * One pane's control handlers, on its slot's leg, `leaf` being the pane's place in the layout.
   *
   * TAKES THE SLOT, NOT THE `LegState`. A `LegState` carries no identity, and a handler needs its leg's key as well as
   * its state — to say which leg a `stop` or an `extend` is for — so the slot, which carries both, is what is passed,
   * and a separate leg parameter would be a way for the two to disagree.
   *
   * **A PICK IS NOT ANSWERED HERE.** Every pick that changes anything replaces the pane, which needs the layout tree,
   * and this file has none: `pane-host.ts` adds `pick` to what this returns.
   */
  const events = <K extends Leg>(slot: PaneSlot<K>, leaf: LeafId): Omit<PaneEvents, 'pick'> => ({
    // ONE SPEED FOR THE WORKSPACE, NOT PER VIEW — every view's step controls read and set the same value.
    speed: deps.speed,
    setSpeed: deps.setSpeed,
    ...ownFlags(leaf, slot.leg),
    ...(deps.clifLoad !== undefined ? { clifLoad: deps.clifLoad } : {}),
    ...(deps.asmIntent !== undefined ? { asmIntent: deps.asmIntent } : {}),
    ...(deps.asmLoad !== undefined && slot.leg === 'asm' ? { asmLoad: deps.asmLoad(leaf) } : {}),
    ...(deps.llvmLoad !== undefined ? { llvmLoad: deps.llvmLoad } : {}),
    legReason: () => slot.resolve(session).status.reason,
    back: () => {
      const leg = taken(slot)
      endRun(slot, leg, session.client)
      pause(leg)
      leg.hist.back(stopsOf(slot))
      draw()
    },
    forward: () => {
      const leg = taken(slot)
      endRun(slot, leg, session.client)
      pause(leg)
      onward(slot, leg)
      draw()
    },
    // **`⏭`, IN ORDER** (hidden-recording spec §4.1): pressed again, it drops its wait, and that alone, since the run
    // on screen may go on for a view that stays, or it stops its run, at a stop of the view's (`onToStop`); in a view
    // about to leave its run, which is posted nothing, it waits (`pressedAhead`) to run the leg this view goes to; on a
    // recording not ended, which the worker still holds, it runs it to its end or its step cap, the ring following;
    // anywhere else it goes to the newest kept stop: an end, a refusal, or the cap.
    toNewest: () => {
      if (joined(slot)) return
      const leg = slot.resolve(session)
      const { client } = session
      const sameGen = !client.awaitingRun && leg.gen === client.gen
      if (sameGen && toEndAhead(leg, slot)) {
        leg.pressedAhead.delete(slot)
        draw()
        return
      }
      taken(slot)
      pause(leg)
      if (sameGen && leg.running) {
        endRun(slot, leg, client)
        onToStop(leg, slot)
      } else if (sameGen && leaving(slot)) pressAhead(slot, leg, '⏭')
      else {
        endRun(slot, leg, client)
        if (!(leg.done === null && startRun(leg, slot.key, client, null, deps.heads))) leg.hist.toNewest(stopsOf(slot))
      }
      draw()
    },
    // RESOLVED AT THE CLICK LIKE EVERY OTHER HANDLER HERE, AND THE PLAYER THEN HOLDS THE LEG IT
    // RESOLVED TO — `play` sets the flag ON that `LegState` (`LegState.playing`), which is what makes a
    // second click a stop rather than a second run.
    //
    // PLAYBACK STAYS WITH THE LEG, NOT THE PANE. A play head is a property of a history, and a view closed or
    // switched is not the user un-pressing play; more concretely, two views may show the same leg, so stopping
    // playback with one would silently stop the other's. An unwatched leg plays on only as far as its worker records
    // under its cap, at which the player stops it.
    play: () => {
      if (joined(slot)) return
      const leg = taken(slot)
      endRun(slot, leg, session.client)
      play(leg, slot)
      if (leg.playing && leaving(slot)) pressAhead(slot, leg, '⏵')
    },
    // **A REWIND ONLY WHERE A SEEK CANNOT REACH STEP 0 AND THE WORKER CAN ANSWER ONE** (hidden-recording spec §6). The
    // ring keeps step 0 exactly while nothing was evicted, and the worker holds the leg's recording only while its
    // frames are the client's generation: during a recompile the new generation's `compiled` reply would reset the
    // epoch under a rewind the worker took for it, and after an edit that did not parse it holds nothing, though
    // `awaitingRun` is false. There a seek goes as far back as the ring keeps; a recompile's new generation starts
    // from 0.
    restart: () => {
      const leg = taken(slot)
      const { client } = session
      // **NOT ON A HELD RING OR ONE ABOUT TO BE LEFT** (`still`), nor `extend` or a frontier `▶` there.
      if (leg.hist.evicted && leg.gen === client.gen && !still(slot, leg)) {
        rewindLeg(leg)
        client.rewind(slot.key, leg.epoch)
      } else {
        endRun(slot, leg, client)
        leg.hist.toStart()
      }
      draw()
    },
    extend: () => {
      const leg = taken(slot)
      // NOT ON A HELD RING, as `restart` says.
      if (!still(slot, leg)) session.client.extend(slot.key, leg.epoch)
    },
    ...linkedRowClick(slot, leaf),
    // OMITTED ENTIRELY ON THE TM LEG, mirroring `linkedRowClick` above — `PaneEvents.linkLambda` is
    // optional under `exactOptionalPropertyTypes`, and the TM pane has no λ term to click.
    ...(slot.leg === 'lambda'
      ? {
          linkLambda: (node: number) => {
            const wiring = linkWiring()
            if (!wiring.linkable) return
            wiring.setLinkTo(node, 'lambda')
          },
        }
      : {}),
  })

  return { play, toggle, events }
}
