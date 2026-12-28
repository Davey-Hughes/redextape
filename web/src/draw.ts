import type { EditorView } from '@codemirror/view'
import { type LegKey, tmEncodingOfKey } from './flag-keys'
import { type HeadOf, headsOf } from './head-report'
import { focusIsDrawn, setFocus } from './highlight'
import type { LambdaPane } from './lambda-pane'
import type { LambdaTrees, TreeFor } from './lambda-trees'
import { type Focus, isCoincident, type Link, runningFocus, sourceNodeOwner, staysPut } from './link'
import type { LambdaLinkState } from './link-status'
import type { LinkWiring } from './link-wiring'
import { isLinkedLeg, LINKED, type LinkedLeg, perLinkedLeg } from './linked-legs'
import type { PaneHost } from './pane-host'
import { type LeafId, type LegOf, onPage, type PaneCollection, type PaneEntry } from './panes'
import type { LegFrame } from './protocol'
import { type Lines, type ProgramResult, programRows, programSegments, type ResultEntry } from './readout'
import type { UnseenViews } from './replies'
import { BINARY, lambdaEnded, RUN_ENDED, resultMarked } from './result-mark'
import { isLegHeld, type Session } from './sessions'

/**
 * ONE FRAME, PAINTED ONCE — the per-frame pass that runs on every recorded frame during playback.
 *
 * THE ORDER INSIDE IT IS LOAD-BEARING. The render loop below calls a linked leg's `setFocus` before
 * `PaneSlot.render` because `TmPane`'s `#drawTable` runs unconditionally on every render, so a focus handed
 * over afterwards would build every row against the previous frame's value and rebuild them all on the next
 * call. Read the inline notes before reordering anything here.
 *
 * `view` IS A THUNK, NOT A VALUE — `main.ts` declares `let view: EditorView` and does not assign it until
 * the `EditorView` construction runs, well after this factory is called, so a value parameter would
 * capture `undefined` forever. Same shape `link-wiring.ts` already uses for the same variable and the
 * same reason.
 *
 * `panes: PaneCollection`: `pane-host.ts`'s `applyLayout` derives which panes exist from the layout tree,
 * so a leg can hold any number of panes, reached through the collection.
 *
 * `leaves: () => number` IS A THUNK RATHER THAN A NUMBER: the leaf count changes under a split or a close,
 * and `draw()` runs on every recorded frame during playback, so a value captured once at construction would
 * go stale the first time either happened. `draw.ts` DOES NOT IMPORT `layout.ts` TO COMPUTE THIS ITSELF —
 * `main.ts` holds the one `LayoutNode` this app has; a second way to ask "how many leaves" here would be a
 * second opinion about a tree this module has no other reason to know exists.
 *
 * `sourceAvailable: () => boolean` IS `leaves`' SIBLING IN EVERY RESPECT — another fact about the one
 * tree `main.ts` holds, asked live because a split or a close moves it, and phrased as a thunk over that
 * tree rather than as a `layout.ts` import here for the reason above. It is the one input the split
 * menu needs beyond the kinds, which are fixed.
 */
export function createDraw(deps: {
  view: () => EditorView
  session: Session
  panes: PaneCollection
  links: LinkWiring
  /** The λ trees the views draw — asked here for each connected view's displayed step (spec §4). */
  trees: LambdaTrees
  /** Views to seed from the session (`replies.ts`'s `UnseenViews`); each is seeded when next drawn on the page. */
  unseen: UnseenViews
  /** What seeds a view in `unseen` when it is shown — `pane-host.ts`'s, so every route tells a view the same. */
  seedPane: PaneHost['seedPane']
  leaves: () => number
  sourceAvailable: () => boolean
  /**
   * Whether the tree on screen holds this view — false for a view kept alive in an arrangement the workspace
   * remembers (the view layouts spec §5). A hidden Stage tab is in the tree, so it answers true.
   */
  arranged: (id: LeafId) => boolean
  readout: { show(program: ProgramResult | null, lines: Lines, entries: readonly ResultEntry[]): void }
  /** The program's last result, as `replies.ts` stored it. */
  program: () => ProgramResult | null
  /** The runs the readout has an entry for beside λ's (`view-legs.ts`). */
  entries: () => readonly ResultEntry[]
  /**
   * The run of `leg` the results line has of its own, which the link line reads a construct's instructions or states by
   * while the tree on screen holds no view of one. **THE LAST ONE WITH SOMETHING TO SAY**: the link index knows nothing
   * of a run still to be answered, and the line would say that the construct emits nothing.
   */
  resultsKey: (leg: 'rxm' | 'tm') => LegKey
  /**
   * Whether a view draws its own step controls — spec §8's `steps` switch. A thunk, for `leaves`' reason:
   * the switch moves under a `draw()` that did not cause it.
   */
  stepsInView: () => boolean
  /** Whether the views are drawn as a stage — spec §5. A thunk, for `leaves`' reason. */
  stage: () => boolean
  /** The one bottom bar, brought up to date once per frame after every pane has been painted (spec §8). */
  stepBar: { update(): void }
  /** Where the program's play heads are, for its worker (`head-report.ts`), reported at the end of each draw. */
  heads: { report(read: () => readonly HeadOf[]): void }
}): () => void {
  const {
    view,
    session,
    panes,
    links: linkWiring,
    trees,
    unseen,
    seedPane,
    leaves,
    sourceAvailable,
    arranged,
    readout,
    program,
    entries,
    resultsKey,
    stepsInView,
    stage,
    stepBar,
    heads,
  } = deps
  return () => {
    // "THE" λ, RXM AND TM PANES, RESOLVED THROUGH THE COLLECTION RATHER THAN CLOSED OVER — AND ANY MAY
    // BE ABSENT. `closeLeaf` refuses only the last leaf in the TREE, so a leg can be left with no pane,
    // and `applyLayout` persists the new tree BEFORE calling `draw()`: a throw here for an empty leg would
    // repeat on every frame and come back on reload. `PaneCollection.active` is the one place that
    // answers this question, and it answers `undefined` when the leg is empty; see its own doc for how it
    // picks among several panes of the same kind — the pane the user focused most recently, falling back
    // to insertion order.
    //
    // A LEG WITH NO PANE CONTRIBUTES NOTHING, RATHER THAN BEING FAKED WITH A DEFAULT. The scalar reads
    // below (`running`'s `hist` reads, the source editor's `lam.hist...`) feed the ONE shared status
    // line and the ONE source editor's decoration, neither of which has a per-pane identity. What a
    // leg with NO pane contributes is `null` at both sites.
    //
    // **WHICH PANE ANSWERS DEPENDS ON WHAT THE READER READS.** `lam` and `running` ask `active` — in Stage
    // possibly a view off the page. They read the leg's own history through the pane's slot, which is live
    // whether or not the pane is drawn, so a hidden pane still answers truly for its leg; and part 2's spec §8
    // keeps the step bar on "the last view that could" step, so a hidden view's leg can still move. The λ link
    // clause after the render loop asks `shown` instead, because it reads a view's own pin and tree, which
    // only a view on the page has fresh (`PaneCollection.shown`'s doc).
    //
    // **NEVER A VIEW THE TREE ON SCREEN DOES NOT HOLD** (the view layouts spec §5): a view kept alive in a
    // remembered arrangement is no one's to watch, where a hidden Stage tab has a tab that names it. With the λ view
    // toggled off, the source editor carries no running focus of a term no view shows.
    const watched = (e: { readonly id: LeafId }): boolean => arranged(e.id)
    const lam = panes.active('lambda', watched)?.slot.resolve(session)
    // EACH LINKED LEG'S OWN RUNNING FOCUS — its `LINKED` entry's `focusNode`, NOT `lam.hist.current?.owner` below.
    // Design table (`2026-08-10-plan5c-dual-focus-design.md` §4.2). Each pane reports what ITS OWN leg
    // is doing right now — the two clocks never synchronize (§0), so feeding the δ-table from the λ
    // leg's owner would show it whatever the OTHER model was doing, not its own. `sourceNodeOwner` wraps
    // the already-resolved node id as an `Owner` so it goes through the same `runningFocus` every other
    // leg does.
    //
    // COMPUTED BEFORE THE RENDER LOOP BELOW, NOT AFTER — ONE `#drawTable` PER FRAME, NOT TWO. Nothing
    // here reads anything a render writes (`runningFocus` wants `linkable`/`index`/the leg's `hist`, none of
    // which `PaneSlot.render` touches), so hoisting this ahead of the render loop changes nothing
    // observable — it only has to be resolved before the loop reaches a linked leg's pane, which the loop's
    // own comment covers.
    //
    // `active !== undefined` IS A THIRD GATE ALONGSIDE `linkable`/`index`, NOT A NULL-CHECK BOLTED ON. With
    // no view on a leg there is no run being watched there, so there is nothing for a running focus to mark — and
    // feeding `sourceNodeOwner(null)` through anyway would report a definite "the machine is nowhere" where the
    // honest answer is "no one is asking".
    //
    // A leg's focus marks the rows of its views and feeds the status line's coincidence; the source
    // editor's focus mark stays λ's, as Plan 5c's dual-focus design settled.
    const runningIn = <K extends LinkedLeg>(leg: K, entry: PaneEntry<K> | undefined): Running => {
      const index = linkWiring.index
      if (!linkWiring.linkable || index === null || entry === undefined) {
        return { focus: null, link: null, key: null }
      }
      const state = entry.slot.resolve(session)
      // Held cross-generation frames still carry old-generation pcs that must not resolve in the new LinkIndex.
      if (isLegHeld(state) && state.gen !== session.client.gen) {
        return { focus: null, link: null, key: null }
      }
      const slotKey = entry.slot.key
      const rxmKey = entry.slot.rxmKey
      const frame = state.hist.current
      const focus = runningFocus(
        index,
        sourceNodeOwner(frame === undefined ? null : LINKED[leg].focusNode(frame, index, slotKey)),
      )
      const link = focus === null ? null : index.linkFor(focus.node, rxmKey !== null ? { rxmKey } : { tmKey: slotKey })
      return { focus, link, key: slotKey }
    }
    const running = perLinkedLeg((leg) => runningIn(leg, panes.active(leg, watched)))

    // THE SPLIT MENU'S SHARED INPUT, RESOLVED ONCE PER FRAME RATHER THAN ONCE PER PANE: "is there a source leaf" is a
    // question about the one tree, so this is the same fan-out `running` above already performs.
    const canCreateSource = sourceAvailable()

    // THE DRAW PASS, OVER EVERY PANE. `setFocus` runs BEFORE `render` for a linked leg's pane and for the
    // reason above; `running[leg].link` is the SAME value handed to every pane under the active pane's key, which all
    // show the one run it was read off.
    for (const p of panes.all()) {
      // **A VIEW THAT IS NOT ON THE PAGE IS NOT PAINTED** (spec §5). In Stage every host but one is in
      // `pane-host.ts`'s map and out of the document, and a `render` into a detached subtree is work whose
      // only observer is the next `innerHTML` read. Selecting a tab re-attaches the host and ends in a
      // `draw()`, so nothing comes back stale.
      if (!p.host.isConnected) continue
      // ONE LOCAL FOR THE ONE CAST THIS WHOLE PANE NEEDS, WHICH `LINKED`'s `pane` HOLDS — `p.pane` IS `PaneView<T>`,
      // the narrow type `PaneSlot.render` requires (see that type's own doc), which does not carry the view classes'
      // own methods; `null` on a leg no link reaches keeps every read below honest about which leg it is on.
      //
      // **BY THE VIEW'S KIND, NOT ITS SLOT'S LEG**: an `llvm` view binds the rxm leg, and its entry is its own.
      const kind = p.kind
      const linked = isLinkedLeg(kind) ? kind : null
      const machine = linked === null ? null : LINKED[linked].pane(p)
      // A VIEW NOT TOLD ITS PROGRAM, off the page when it came, or on it as its listing landed or its run answered, is
      // seeded from what the session kept: because it is in `unseen`, whatever its leg, so `SEED` reaches every leg
      // with a program here.
      const seeded = unseen.has(p.pane)
      if (seeded) {
        seedPane(p)
        unseen.delete(p.pane)
      }
      const leg = p.slot.resolve(session)
      const slotKey = p.slot.key
      const rxmKey = p.slot.rxmKey
      const targetKey = rxmKey ?? slotKey
      if (machine !== null && linked !== null) {
        // A PANE UNDER ANOTHER KEY SHOWS ANOTHER RUN, under other flags: its focus is where that run is, in the rows of
        // that run's own program.
        const { link } =
          slotKey === running[linked].key ? running[linked] : runningIn(linked, p as unknown as PaneEntry<LinkedLeg>)
        machine.setFocus(link === null ? [] : LINKED[linked].rows(link, null, targetKey))
        // THE RESULT MARK, BEFORE `render` FOR `setFocus`'s REASON, asked again at every draw so that a result landing
        // after the frames, or a step back, moves it. With it the run's bit order, read straight from the slot's key.
        const ended = endedAt(linked, leg.hist.current as LegFrame[LegOf<LinkedLeg>] | undefined)
        machine.setResult(resultMarked(program(), p.slot.key, leg, ended), tmEncodingOfKey(p.slot.key) === BINARY)
      }
      p.slot.render(session, p.pane, leg)
      // **THE SEED DROPPED THE PIN AND ITS SCROLL, AND BOTH ARE GIVEN BACK AFTER THE VIEW'S RENDER.** Its `setProgram`
      // dropped the pin the view held and any link row still waiting in its grid — rightly, since the view had turned
      // `link-wiring.ts`'s fan-out into rows of the content it held before the seed, if any. The pin is resolved here
      // against `linkWiring.index`, the index this frame's pin is current against, so a view shown frames later still
      // gets the right rows.
      //
      // `scrollTo` IS THE FAN-OUT'S (`staysPut`): a pin made in the source, in another kind's view or in another run
      // scrolls the view to it, held until the run moves, as it does a view that saw the compile and is shown after the
      // link (`VirtualGrid.scrollToRow`); a pin made in this view, or in its run, only paints, as it does there.
      //
      // **AFTER `render`, NOT BEFORE IT.** The seed's `setProgram` nulled the view's frame, so a scroll written before
      // `render` would be held against a `null` frame, and `render`'s own draw of this tick's frame would release it
      // at once. After it, the view shows this tick's frame, and the draw `setLink` makes holds against that.
      //
      // Resolved once, and only for a view seeded this frame.
      const seededPin =
        seeded && linkWiring.linkable && linkWiring.link !== null && linkWiring.index !== null
          ? linkWiring.index.linkFor(linkWiring.link.node, rxmKey !== null ? { rxmKey } : { tmKey: slotKey })
          : null
      if (seeded && machine !== null && linked !== null) {
        const pin = linkWiring.link
        machine.setLink(
          seededPin === null ? [] : LINKED[linked].rows(seededPin, pin, targetKey),
          pin !== null && !staysPut(pin, p),
        )
      }
      // WHICH LAYOUT GESTURES THIS PANE OFFERS — driven from here because they are facts about something OTHER than
      // the frame just rendered, so a caller with no render loop of its own has no other per-frame hook to drive them
      // from.
      // `leaves() > 1` is "not the last leaf on the page", not "not the last leaf on THIS pane's leg" — a
      // lone TM pane still offers close as long as any other view exists beside it.
      //
      // THE THIRD ARGUMENT IS WHAT THE SPLIT MAY CREATE, and it rides this call rather than a setter of
      // its own — `PaneView.setLayoutControls`'s own doc has that argument.
      // `!stage()` IS THE SPLIT REFUSAL: in Stage a split can never apply, because the stage draws ONE view over a tab
      // strip and a split of it would be invisible — umbrella §4 rule 4's "removed where it can never apply in that
      // view". On the Stage the toggles choose the tabs, and nothing adds a view beside the focused one. The source
      // view, one editor with nothing to duplicate into (`splitLeaf`'s doc), has no entry: `applyLayout` refuses it.
      p.pane.setLayoutControls(leaves() > 1, !stage(), { sourceAvailable: canCreateSource })
      // WHICH STEP CONTROLS THIS VIEW DRAWS — driven from here because it is a fact about the workspace
      // rather than about the frame just rendered, so this per-frame pass is the only hook a caller with
      // no render loop of its own has.
      p.pane.setStepsShown(stepsInView())
    }

    // RESOLVED ONCE, HERE, FOR `drawLink` BELOW. `draw()` runs on every recorded frame during
    // playback, and `index.linkFor` walks `#spanOf`/`#ownedBy` over the wire's parallel arrays — not
    // free. The λ views need none of it: each marks the pinned construct's nodes in the tree it draws.
    const activeRxm =
      panes.active('rxm', watched) ??
      panes.active('clif', watched) ??
      panes.active('asm', watched) ??
      panes.active('llvm', watched)
    const activeTm = panes.active('tm', watched)
    const statusRxmKey = activeRxm?.slot.rxmKey ?? resultsKey('rxm')
    const statusTmKey = activeTm?.slot.key ?? resultsKey('tm')
    const l: Link | null =
      linkWiring.linkable && linkWiring.link !== null && linkWiring.index !== null
        ? linkWiring.index.linkFor(linkWiring.link.node, { rxmKey: statusRxmKey, tmKey: statusTmKey })
        : null
    const emits = perLinkedLeg((leg) => {
      if (l === null || linkWiring.link === null || linkWiring.index === null) return false
      const entry = panes.active(leg, watched)
      const rxmKey = entry !== undefined ? entry.slot.rxmKey : leg === 'tm' ? null : statusRxmKey
      const slotKey = entry !== undefined ? entry.slot.key : leg === 'tm' ? statusTmKey : statusRxmKey
      // NOTHING IS KNOWN OF A RUN THAT HAS NOT ANSWERED, and the line is not to say then that the construct emits
      // nothing. **ASKED OF THE INDEX, NOT OF THE RUN'S LEG**: a clif or an asm view brings what its rxm run owns, and
      // the page may hold no leg for that run. A run refused has answered, and owns nothing.
      if (!linkWiring.index.knows(rxmKey ?? slotKey)) return true
      const legLink =
        (rxmKey !== null && rxmKey === statusRxmKey) || (leg === 'tm' && slotKey === statusTmKey)
          ? l
          : linkWiring.index.linkFor(linkWiring.link.node, rxmKey !== null ? { rxmKey } : { tmKey: slotKey })
      return LINKED[leg].rows(legLink, linkWiring.link, rxmKey ?? slotKey).length > 0
    })
    // PER-LEG, NOT PER-PANE — every λ view marks the same pinned construct, read once and fanned out.
    // READ HERE, AND NOT ONLY IN `setLinkTo`: each step's tree must be marked as it arrives, and every
    // stepping control routes through `draw()` rather than through `setLinkTo`.
    const pin = linkWiring.linkable && linkWiring.link !== null ? linkWiring.link.node : null
    // THE λ-ONLY PER-FRAME PASS. The pin is per-leg (one construct, fanned out); each pane is told its own build and
    // the tree for its own step.
    for (const p of panes.of('lambda')) {
      // THE SAME SKIP THE MAIN LOOP TAKES, for the same reason (Plan 7 part 2 spec §5) — and a hidden view
      // therefore asks the worker for no tree until its tab is next selected (part 4's spec §5.5).
      if (!p.host.isConnected) continue
      const pane = p.pane as LambdaPane
      const leg = p.slot.resolve(session)
      pane.setBuild(trees.buildOf())
      // The result is asked again at every draw, as the machine views'.
      const treeFor: TreeFor = leg.hist.current === undefined ? { kind: 'none' } : trees.want(leg.hist.currentStep)
      pane.renderTree(treeFor, pin, resultMarked(program(), p.slot.key, leg, lambdaEnded(treeFor)))
    }

    // THE RUNNING FOCUS: a SECOND, INDEPENDENT layer from `l`/`link` above, computed here rather than
    // fed by `l` — `link` is the pin a click set, `focus` is the marker that moves every β-step, and
    // `runningFocus` deliberately knows nothing about `link` (see its own doc). GATED ON `linkable`,
    // NOT ONLY `index !== null` — the same distinction `linkAtSourceOffset` already draws: `index` can
    // be non-null and still stale (see `linkable`'s own doc in `link-wiring.ts`), and `runningFocus`
    // only ever sees `null` for the case where `index` itself is null.
    // `lam !== undefined` FOR THE REASON `running` ABOVE TAKES `active !== undefined`, and here the
    // consequence is visible rather than internal: with no λ pane the source editor's focus decoration
    // is cleared by the `focus === null` branch below, which is what a user who just closed the last λ
    // pane should see — a highlight tracking a reduction nobody is watching is a claim about an empty
    // screen.
    const focus =
      linkWiring.linkable && linkWiring.index !== null && lam !== undefined
        ? runningFocus(linkWiring.index, lam.hist.current?.owner ?? 'None')
        : null
    // ONE MORE `sourceSpan` CALL, ACCEPTED RATHER THAN AVOIDED — `runningFocus` already resolved (and
    // discarded) a span internally just to answer "does the index carry this node"; see its own doc for
    // why its return type carries no span for a caller that only wants the claim. This walk is over the
    // same small index `l` above already walks per frame, not the `frame_cost_probe`-scale cost that
    // motivated resolving `l` exactly once and sharing it.
    const focusSpan = focus !== null && linkWiring.index !== null ? linkWiring.index.sourceSpan(focus.node) : null
    // THE ONE COINCIDENCE THIS APP EXISTS TO SHOW: the pin and the running focus naming the SAME
    // node. Not two overlapping highlights on one span — its own class (`.is-focus-coincident`,
    // `style.css`), so a user reads "the run just reached what you pinned" as one signal.
    const sourceFocus =
      focus === null || focusSpan === null
        ? null
        : { span: focusSpan, claim: isCoincident(linkWiring.link, focus) ? ('coincident' as const) : focus.claim }
    // ONLY A FOCUS THE MARK IS NOT DRAWN FROM ALREADY: this runs at every frame of a run.
    if (!focusIsDrawn(view().state, sourceFocus)) view().dispatch({ effects: setFocus.of(sourceFocus) })
    // `drawLink` RUNS HERE, AFTER THE RENDER LOOP, NOT AT THE TOP OF THIS FUNCTION — `link-status.ts`'s
    // SECOND job needs `running` (resolved above the render loop) to answer whether it coincides with the
    // pin. What it reads is settled by here, and the readout pass below reads nothing it writes.
    // THE λ HALF OF THE STATUS COMES FROM THE VIEW THAT DREW THE TREE (Plan 7 part 4 spec §5.4), after the
    // loop above has handed it this frame's pin.
    //
    // **A VIEW OFF THE PAGE DREW NOTHING.** The loop above skipped it, so its pin and its tree are whatever
    // it last drew, and asking it would answer for an earlier pin. So the view is `shown`'s: of the λ views on
    // the page, the one focused most recently. With no λ view on the page there is no term on screen to
    // explain, which is `'absent'`.
    const drewLambda = panes.shown('lambda', onPage)
    const lambdaLink: LambdaLinkState =
      drewLambda === undefined
        ? 'absent'
        : linkWiring.index === null || linkWiring.index.lambdaText === ''
          ? 'declined'
          : (drewLambda.pane as LambdaPane).linkState()
    linkWiring.drawLink(
      l,
      perLinkedLeg((leg) => isCoincident(linkWiring.link, running[leg].focus)),
      lambdaLink,
      emits,
    )

    // THE READOUT (spec §9): the program's, whichever view is focused, since every view shows the program.
    readout.show(program(), { segments: programSegments, rows: programRows }, entries())

    // THE BAR (spec §8), AFTER THE READOUT AND AFTER EVERY PANE. It resolves its own target through the
    // thunks `main.ts` gave it, so this call is only "a frame has been painted, say what is true now" —
    // the same division `readout.show` above takes, and the reason `draw.ts` still needs no layout tree.
    stepBar.update()

    // THE HEADS, ONCE EVERY VIEW IS DRAWN (hidden-recording spec §5.7). `shown` is written first, for every leg, from
    // the views on the page, so the heads the reporter reads at its frame say which legs are seen.
    // **BY THE LEG A VIEW BINDS**, so an llvm view counts as showing rxm, whose frames it draws.
    const live = session.legs
    const seen = new Set(
      panes
        .all()
        .filter(onPage)
        .map((p) => p.slot.key),
    )
    for (const [key, leg] of live) leg.shown = seen.has(key)
    heads.report(() => headsOf(live))
  }
}

/** Where one run is: the construct its frame belongs to, that construct's rows, and the key of the leg read. */
type Running = { readonly focus: Focus | null; readonly link: Link | null; readonly key: LegKey | null }

/** Whether the frame a view of `kind` shows proves its run's end, by `RUN_ENDED`; false with no frame. */
function endedAt<K extends LinkedLeg>(kind: K, frame: LegFrame[LegOf<K>] | undefined): boolean {
  return frame !== undefined && RUN_ENDED[kind](frame)
}
