import { canRecordFurther } from './controls'
import type { FieldWidth } from './field-width'
import type { LinkWiring } from './link-wiring'
import { isLinkedLeg, LINKED } from './linked-legs'
import type { LlvmIr } from './llvm-ir'
import type { PaneEvents, ProgramEncoding } from './pane-chrome'
import { createPlayer } from './player'
import type { Leg, LegFrame } from './protocol'
import type { SessionClient } from './session-client'
import {
  isLegHeld,
  type LegState,
  type PaneSlot,
  rewindLeg,
  type SessionRegistry,
  startRun,
  type ViewBinding,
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
  sessions: SessionRegistry
  draw: () => void
  /** The workspace's speed, in steps a second — read by the player on every frame. */
  speed: () => Speed
  /** Set the workspace's one speed — `main.ts` writes the workspace and draws. */
  setSpeed: (s: Speed) => void
  /** The program's one encoding, handed to every view as `speed` is, for a TM view's `⋯` menu to show and choose. */
  encoding?: ProgramEncoding
  /** The program's one field width, handed to every view as `speed` is; a caller without it builds no width box. */
  fieldWidth?: FieldWidth
  /** The page's `pkg-clif` load, handed to every view as `fieldWidth` is, for a CLIF view to say. */
  clifLoad?: NonNullable<PaneEvents['clifLoad']>
  /** The program's one listing, handed to every view as `fieldWidth` is, for a CLIF view to show and switch. */
  clifListing?: NonNullable<PaneEvents['clifListing']>
  asmConfig?: NonNullable<PaneEvents['asmConfig']>
  asmIntent?: NonNullable<PaneEvents['asmIntent']>
  asmRetry?: NonNullable<PaneEvents['asmRetry']>
  /** The page's LLVM IR, by session, handed to every view as `clifLoad` is, for an llvm view of the slot's session. */
  llvm?: Pick<LlvmIr, 'load' | 'want' | 'retry'>
  linkWiring: () => LinkWiring
  /** Post the program's heads at once (`head-report.ts`'s `now`), which a run's start does (`startRun`). */
  heads: () => void
}): {
  play<T>(leg: LegState<T>): void
  events<K extends Leg>(slot: PaneSlot<K>): PaneEvents
} {
  const { sessions, draw, linkWiring } = deps
  const player = createPlayer({ speed: deps.speed, draw })

  /**
   * Start or stop `leg` playing — playback is `player.ts`'s one animation-frame loop, which walks
   * recorded frames and holds or stops at the frontier, never asking the worker for more. **A START STOPS FOLLOWING**,
   * so that the frames arriving do not carry the head past the speed it plays at.
   *
   * `<T>(leg: LegState<T>)`, because this function toggles a leg and never looks at a frame: `T` is
   * unused in the body, which is that claim written in the type.
   *
   * **IT DRAWS, BECAUSE THE PLAYER ONLY DRAWS WHEN A STEP IS TAKEN.** The play button shows `⏸` from
   * `LegState.playing`, and the first step at 8/s is ~125 ms away (a full second at 1/s); a pause takes no
   * step at all, so without this the button would go on saying `pause` after the click that paused it.
   */
  const play = <T>(leg: LegState<T>) => {
    if (!leg.playing) leg.hist.follow(false)
    player.toggle(leg)
    draw()
  }

  /**
   * End `⏭`'s run on `leg`, or its wait on a held ring, before a step gesture moves the head (hidden-recording spec §6):
   * the ring stops following, and a `stop` goes to the worker while it holds the leg's recording, as `restart` says
   * when; after a recompile the new generation's build ended the run.
   */
  const endRun = (leg: LegState<unknown>, l: Leg, client: SessionClient): void => {
    if (leg.running && leg.gen === client.gen) client.stop(l, leg.epoch)
    if (leg.running || leg.runAfterHold) leg.hist.follow(false)
    leg.running = false
    delete leg.runAfterHold
  }

  /** `◀`, `▶` and `⏭` stop `⏵` on the leg they move (spec §6); `↺` leaves it playing on from step 0. */
  const pause = (leg: LegState<unknown>): void => {
    if (leg.playing) player.toggle(leg)
  }

  /**
   * The leg a step-control gesture acts on, taken from any shared link's position it was pending towards — Plan 7 part
   * 6a spec §5.4: a user stepping, playing, restarting or continuing a leg has taken it from the link, and the link
   * neither moves it nor runs it towards that step.
   */
  const taken = <K extends Leg>(slot: PaneSlot<K>): LegState<LegFrame[K]> => {
    const leg = slot.resolve(sessions)
    delete leg.pending
    return leg
  }

  /**
   * A linked view's row click, under the `PaneEvents` member its `LINKED` entry names (`linkState` for TM, `linkInstr`
   * for the others), and OMITTED ENTIRELY ON THE λ LEG, not set to `undefined` — both members are optional under
   * `exactOptionalPropertyTypes`, which distinguishes "absent" from "present and undefined". The λ pane has no rows to
   * click. What a row links is the entry's `click.link`: an rxm instruction by its owner (Plan 7 part 5 spec §6.6),
   * where one `defunc` minted has none and `linkInstr` says so on the status line; a TM state by its node.
   *
   * DECIDED FROM THE SLOT'S KIND, ONCE, AT CONSTRUCTION — not per click like `events`' other handlers, and sound for
   * two reasons. Which handlers a pane HAS is a fact about the pane's shape (the λ pane has no δ-table to click), and
   * `events`' object is built once and then held by the pane for the life of the page, so there is no later moment at
   * which a spread could take effect anyway. The second reason is `PaneSlot`'s: a slot's kind cannot change, so a fact
   * decided from it at construction cannot go stale the way one decided from its session would.
   */
  const linkedRowClick = (slot: PaneSlot<Leg>): Pick<PaneEvents, 'linkInstr' | 'linkState'> => {
    // **BY THE SLOT'S KIND, NOT ITS LEG**: an `llvm` view binds the rxm leg, and its rows' click is its own.
    const kind = slot.kind
    if (!isLinkedLeg(kind)) return {}
    const { click } = LINKED[kind]
    return {
      [click.event]: (row: number | null) => {
        const state = slot.resolve(sessions)
        if (isLegHeld(state) && state.gen !== sessions.entryOf(slot.binding.session).client.gen) return
        click.link(linkWiring(), row)
      },
    }
  }

  /** `llvm` asked of the session `slot` shows when each is called, so that it follows a rebind. */
  const llvmOf = <K extends Leg>(
    llvm: NonNullable<typeof deps.llvm>,
    slot: PaneSlot<K>,
  ): NonNullable<PaneEvents['llvm']> => ({
    load: () => llvm.load(slot.binding.session),
    want: () => llvm.want(slot.binding.session),
    retry: () => llvm.retry(slot.binding.session),
  })

  /**
   * One pane's control handlers, resolved through its slot's binding on every click.
   *
   * TAKES THE SLOT, NOT THE BINDING AND NOT THE `LegState`. A pane is handed this object once, when it is
   * constructed, and keeps it for as long as it lives — `step-controls.ts`'s `stepControls` wires each
   * `addEventListener` exactly once, at construction — and a same-kind pick moves the pane to another
   * session without rebuilding it. A handler that closed over an already-resolved leg would go on driving
   * the leg this pane was bound to WHEN IT WAS BUILT; a handler that closed over a `Binding` VALUE would do
   * the same thing one level up, because `rebind` replaces the binding rather than editing it. The slot is
   * the thing that is still current after a rebind, so the slot is what gets captured and `slot.binding`
   * is read inside each body.
   *
   * THE LEG COMES FROM `slot.binding.leg`, NOT FROM A SEPARATE PARAMETER. A `LegState` carries no
   * identity (5d-i design §3.2b); a binding carries both, so passing the leg apart from it would be a
   * way for the two to disagree.
   */
  const events = <K extends Leg>(slot: PaneSlot<K>): PaneEvents => ({
    // ONE SPEED FOR THE WORKSPACE, NOT PER VIEW — every view's step controls read and set the same value.
    speed: deps.speed,
    setSpeed: deps.setSpeed,
    ...(deps.encoding !== undefined ? { encoding: deps.encoding } : {}),
    ...(deps.fieldWidth !== undefined ? { fieldWidth: deps.fieldWidth } : {}),
    ...(deps.clifLoad !== undefined ? { clifLoad: deps.clifLoad } : {}),
    ...(deps.clifListing !== undefined ? { clifListing: deps.clifListing } : {}),
    ...(deps.asmConfig !== undefined ? { asmConfig: deps.asmConfig } : {}),
    ...(deps.asmIntent !== undefined ? { asmIntent: deps.asmIntent } : {}),
    ...(deps.asmRetry !== undefined ? { asmRetry: deps.asmRetry } : {}),
    ...(deps.llvm !== undefined ? { llvm: llvmOf(deps.llvm, slot) } : {}),
    legReason: () => slot.resolve(sessions).status.reason,
    back: () => {
      const leg = taken(slot)
      endRun(leg, slot.binding.leg, sessions.entryOf(slot.binding.session).client)
      pause(leg)
      leg.hist.back()
      draw()
    },
    forward: () => {
      // **AT THE FRONTIER `▶` OWES THE LEG ONE STEP**, which the next frame pays (`History.awaitStep`), where a next
      // step is to come: on a run still recording, or past a stop it can record further from, which `▶` asks the
      // worker for as `[continue]` does. `canRecordFurther` is `controls.ts`'s call, not re-derived here — see its doc
      // comment. Following stops first, so that the frames after that step leave the head on it.
      const leg = taken(slot)
      const { client } = sessions.entryOf(slot.binding.session)
      endRun(leg, slot.binding.leg, client)
      pause(leg)
      // **ON A HELD RING IT ASKS FOR NOTHING**, as `restart` says, but owes the step where `done` is `null`, so that
      // `▶` waits through the hold as `⏭` does; the hold's first frames empty the ring and drop it.
      if (!leg.hist.forward()) {
        const asks = !isLegHeld(leg) && canRecordFurther(leg.done, client.awaitingRun)
        if (asks) client.extend(slot.binding.leg, leg.epoch)
        if (leg.done === null || asks) {
          leg.hist.follow(false)
          leg.hist.awaitStep()
        }
      }
      draw()
    },
    // **`⏭`, IN ORDER** (hidden-recording spec §4.1): pressed again, it stops its run where it got to, or drops its
    // wait on a held ring; on a same-generation held ring, which is posted nothing, it waits to run when the hold ends
    // (`runAfterHold`); on a recording not ended, which the worker still holds, it runs it to its end or its step cap,
    // the ring following; anywhere else it goes to the newest kept frame: an end, a refusal, or the cap, where `⏭` stops.
    toNewest: () => {
      const leg = taken(slot)
      const { client } = sessions.entryOf(slot.binding.session)
      pause(leg)
      const sameGen = !client.awaitingRun && leg.gen === client.gen
      if (sameGen && (leg.running || leg.runAfterHold)) endRun(leg, slot.binding.leg, client)
      else if (sameGen && isLegHeld(leg)) leg.runAfterHold = true
      else {
        endRun(leg, slot.binding.leg, client)
        if (!(leg.done === null && startRun(leg, slot.binding.leg, client, null, deps.heads)))
          leg.hist.seek(leg.hist.length - 1)
      }
      draw()
    },
    // RESOLVED AT THE CLICK LIKE EVERY OTHER HANDLER HERE, AND THE PLAYER THEN HOLDS THE LEG IT
    // RESOLVED TO — `play` sets the flag ON that `LegState` (`LegState.playing`), which is what makes a
    // second click a stop rather than a second run.
    //
    // PLAYBACK STAYS WITH THE LEG, NOT THE PANE. A play head is a property of a history, and a pane
    // looking away is not the user un-pressing play; more concretely, two slots may be bound to the same
    // leg, so stopping playback on rebind would let one pane's selector silently stop the other pane's
    // playback. An unwatched leg plays on only as far as its worker records under its cap, at which the player stops
    // it. See `PaneSlot.rebind` for the same decision stated where the rebind happens.
    play: () => {
      const leg = taken(slot)
      endRun(leg, slot.binding.leg, sessions.entryOf(slot.binding.session).client)
      play(leg)
    },
    // **A REWIND ONLY WHERE A SEEK CANNOT REACH STEP 0 AND THE WORKER CAN ANSWER ONE** (hidden-recording spec §6). The
    // ring keeps step 0 exactly while nothing was evicted, and the worker holds the leg's recording only while its
    // frames are the client's generation: during a recompile the new generation's `compiled` reply would reset the
    // epoch under a rewind the worker took for it, and after an edit that did not parse it holds nothing, though
    // `awaitingRun` is false. There a seek goes as far back as the ring keeps; a recompile's new generation starts
    // from 0.
    restart: () => {
      const leg = taken(slot)
      const { client } = sessions.entryOf(slot.binding.session)
      // **NOT ON A HELD RING** (`ClifHold` / `AsmHold`), nor `extend` or a frontier `▶` there: its frames are of a
      // recording a switch replaced.
      if (leg.hist.evicted && leg.gen === client.gen && !isLegHeld(leg)) {
        rewindLeg(leg)
        client.rewind(slot.binding.leg, leg.epoch)
      } else {
        endRun(leg, slot.binding.leg, client)
        leg.hist.toStart()
      }
      draw()
    },
    extend: () => {
      const leg = taken(slot)
      // NOT ON A HELD RING, as `restart` says.
      if (!isLegHeld(leg)) sessions.entryOf(slot.binding.session).client.extend(slot.binding.leg, leg.epoch)
    },
    // THE SELECTOR'S PICK, ON THE SESSION AXIS. `PaneSlot.rebind` writes the session and nothing else —
    // the leg is fixed by `K` and has no writer anywhere in the app, which is what keeps `Binding<K>`'s
    // type property (see `PaneSlot`'s doc). `draw()` immediately afterwards because a rebind changes
    // what this pane shows and what the status line narrates, and neither has another path to the DOM. The
    // title-selector reads the pair in force only once a repaint hands it over (`ViewHeader.setBindings`).
    //
    // **A CROSS-KIND PICK IS ACTED ON IN `pane-host.ts`, NOT HERE.** Following a kind change means
    // replacing the pane's whole entry — a different `PaneSlot`, a different pane class and its host — which
    // needs the layout tree, and this file has none.
    // `pane-host.ts`'s `paneEvents` wraps this handler, compares the picked kind against the slot's, and
    // delegates ONLY a same-kind pick here; a cross-kind pick changes the leaf's kind and rebuilds the
    // entry through `applyLayout`. So the pair reaching this line always names this slot's own kind, and
    // the session half is all there is left to take.
    //
    // **SO THE COMPARISON BELOW IS AN ASSERTION, NOT AN ANSWER.** A silent refusal would be an answer —
    // the wrong one, since the app has a real one — where a throw says this layer does not answer the
    // question, which is exactly the true statement. Without the comparison, the line would PROJECT any
    // cross-kind pick onto this slot's kind for any caller that wired a pane straight to these handlers
    // (`new LambdaPane(host, transport.events(slot))` typechecks). `PaneSlot.render` pushes `reg.pairs()` to EVERY
    // pane, so a TM pane's selector lists the λ pair too, and taking the session half of that pick on a TM slot
    // would answer a pick of λ by staying on TM. One `if` keeps the invariant machine-checked rather than
    // comment-checked.
    //
    // IT THROWS RATHER THAN DECLINING: a silent repair would absorb a caller's defect as normal operation, and this
    // class of mistake is a wiring bug in a caller rather than a state a user can reach. Unreachable from the app —
    // `pane-host.ts`'s wrapper is the only production caller of this handler and it never delegates a
    // cross-kind pick here — so this costs one comparison per pick and nothing else.
    // `tests/node/sessions.test.ts` pins both arms.
    rebind: (binding: ViewBinding) => {
      if (binding.kind !== slot.kind) {
        throw new Error(
          `a ${slot.kind} slot cannot take a ${binding.kind} pick: a kind change replaces the pane (pane-host.ts)`,
        )
      }
      slot.rebind(binding.session)
      draw()
    },
    ...linkedRowClick(slot),
    // OMITTED ENTIRELY ON THE TM LEG, mirroring `linkedRowClick` above — `PaneEvents.linkLambda` is
    // optional under `exactOptionalPropertyTypes`, and the TM pane has no λ term to click.
    ...(slot.binding.leg === 'lambda'
      ? {
          linkLambda: (node: number) => {
            const wiring = linkWiring()
            if (!wiring.linkable) return
            wiring.setLinkTo(node, 'lambda')
          },
        }
      : {}),
  })

  return { play, events }
}
