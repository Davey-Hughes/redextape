import { showWorkerError } from './banner'
import { isWidthPinned, LAMBDA_KEY, type LegKey, legOfKey } from './flag-keys'
import { n } from './format'
import { LEG_NAME } from './legs'
import { CURRYING_NAME, CURRYING_SETTING } from './lsp-protocol'
import type { Leg, LegResult, ResultLegs, TmLeg } from './protocol'
import { isCounted, legRows, noSessionRows, type Row } from './results'
import type { SessionLegs } from './sessions'
import { createStripToggle } from './strip-toggle'
import type { Diagnostic } from './types'
import type { ViewLegs } from './view-legs'
import type { ReadoutSwitch } from './workspace'

/**
 * THE READOUT — Plan 7 part 2 spec §9: the program's value and steps, as one line (the strip). The inspector
 * shows the same facts one per line.
 *
 * **THE PROGRAM'S RESULT IS STORED, NOT RENDERED ON ARRIVAL.** `draw()` renders it with the frame's other facts,
 * so a frame with no reply behind it, a switch between the strip and the inspector among them, draws it again
 * without a recompile. `replies.ts` hands the result to `main.ts` and `draw()` renders it.
 *
 * **`#results[data-state]` IS THE PROGRAM'S COMPILE STATE** — `running` while a compile is in flight,
 * `idle` after — whatever the strip is describing; the browser tests wait on it.
 *
 * **NO NORMAL-FORM TEXT.** A normal form can be 64 KiB; the λ view shows it, and so does the inspector.
 */

export type ProgramResult =
  | {
      readonly kind: 'result'
      /**
       * The generation whose compile this is: the `result` reply's own `gen`. The legs may be recording a later one,
       * and a view marks the value only on frames of this one (`result-mark.ts`).
       */
      readonly gen: number
      readonly legs: Readonly<ResultLegs>
      /**
       * The parts of the runs being left (`ResultEntry.left`), as they were at the choice. **THE READOUT SAYS THESE,
       * NOT THOSE IN `legs`**, which the worker counts on until the views have gone.
       */
      readonly held?: ResultLegs
      /** The reply's own `curried`: whether the program was lowered curried, which a TM stopped at a cap is told of. */
      readonly curried: boolean
      /** Where compile's run of each rxm leg stopped (`LegState.total`): that leg's row counts so far only past it. */
      readonly rxmCompiled: Readonly<Record<LegKey, number | null>>
    }
  | { readonly kind: 'no-session'; readonly diagnostics: readonly Diagnostic[] }
  | { readonly kind: 'error'; readonly error: unknown }

type Result = Extract<ProgramResult, { kind: 'result' }>

/**
 * One run the results line has an entry for beside λ's, and the flags line it was asked for with. `left` is on a run
 * that no view is to stay on, whose entry stands for the run chosen until that is counted.
 */
export type ResultEntry = { readonly key: LegKey; readonly flags: string; readonly left?: true }

/**
 * `next`, a program's new result, with the parts of `last`, the one stored, that it is still to be shown with: those of
 * the runs `entries` gives and `next` does not count. **THE WORKER COUNTS NO RUN IN ITS FIRST FILL**, so a `result` at
 * another leg's end would take away the entry of a view that went to a new run, until that run's own.
 */
export function withKeptParts(last: ProgramResult | null, next: Result, entries: ViewLegs['entries']): Result {
  if (last?.kind !== 'result' || last.gen !== next.gen) return next
  const legs = { ...next.legs }
  const rxmCompiled = { ...next.rxmCompiled }
  for (const { key } of entries((k) => isCounted(next, k) || isCounted(last, k))) {
    const part = last.legs[key]
    if (isCounted(next, key) || part === undefined) continue
    legs[key] = part
    if (key in last.rxmCompiled) rxmCompiled[key] = last.rxmCompiled[key] ?? null
  }
  return { ...next, legs, rxmCompiled, ...(last.held === undefined ? {} : { held: last.held }) }
}

/**
 * `r` as the page's runs now leave it, which is two things. A run let go of, that `legs` does not hold and `entries`
 * does not give, loses its part: asked for again, it has none until it is counted. **AND A RUN BEING LEFT IS HELD AT
 * WHAT IT SAYS AT THE FIRST CALL SINCE THE CHOICE** (`held`), which once let go of is its part. So a call is to come
 * between a choice and the next `result`, or what that adds to the run is held too.
 */
export function withoutGone(
  r: ProgramResult | null,
  legs: Pick<SessionLegs, 'has'>,
  entries: readonly ResultEntry[],
): ProgramResult | null {
  if (r?.kind !== 'result') return r
  const held: Record<LegKey, LegResult[Leg]> = {}
  for (const { key, left } of entries) {
    const part = r.held?.[key] ?? r.legs[key]
    if (left && part !== undefined) held[key] = part
  }
  const kept = Object.entries(r.legs).flatMap(([key, part]): [LegKey, LegResult[Leg]][] => {
    if (legs.has(key)) return [[key, part]]
    return entries.some((entry) => entry.key === key) ? [[key, held[key] ?? part]] : []
  })
  const { held: _, ...rest } = r
  return { ...rest, legs: Object.fromEntries(kept), ...(Object.keys(held).length === 0 ? {} : { held }) }
}

/** What the readout says each run is at. */
const saidOf = (r: Result): ResultLegs => ({ ...r.legs, ...r.held })

/**
 * What follows a pinned TM width, in the strip and the inspector (the TM width design, decision 23). With no TM view
 * open there is no width box, so without it a pinned width would read as auto's fit, and a pinned run's overflow
 * fault would point at a control the page does not show.
 */
const PINNED = '(pinned)'

/**
 * What to do about a curried program's TM stopped at a cap, in the words of the source view's `functions` choice: as the
 * strip's line ends, and whole, as the inspector and the strip's tooltip have room for it.
 */
const CURRIED = `${CURRYING_NAME.curried} — try “${CURRYING_NAME['all-at-once']}”`
const CURRIED_WHOLE = `${CURRIED} in the source view’s ⋯`

/** One run in the readout: its name, its rows, and whether it is a curried program's TM that stopped at a cap. */
type Run = {
  readonly key: LegKey
  readonly name: string
  readonly rows: readonly Row[]
  readonly curriedAtCap: boolean
}

/**
 * The runs the readout describes: λ's, then one for each of `entries`. **A RUN WITH NO ROWS IS NOT ONE**: a clif or asm
 * run has none until the worker counts it, and its bare name would say nothing. A run is named as `LEG_NAME` names its
 * leg, and by its flags too where there are others of that leg.
 *
 * **WHETHER A TM STOPPED AT A CAP IS READ OFF THE STORED RESULT ALONE**, as `results.ts` words its steps: words that went
 * as a `continue` took the run on would move what is after them while the rest of the line still said the same.
 */
function runsOf(r: Result, entries: readonly ResultEntry[]): Run[] {
  const legs = saidOf(r)
  const all = [{ key: LAMBDA_KEY, flags: '' }, ...entries]
    .map(({ key, flags }) => ({ key, flags, leg: legOfKey(key), rows: legRows(legs, key, r.rxmCompiled) }))
    .filter(({ rows }) => rows.length > 0)
  return all.map(({ key, flags, leg, rows }) => ({
    key,
    name: all.filter((other) => other.leg === leg).length > 1 ? `${LEG_NAME[leg]} (${flags || '-O0'})` : LEG_NAME[leg],
    rows: isWidthPinned(key)
      ? rows.map((row) => (row.label === 'width' ? { ...row, value: `${row.value} ${PINNED}` } : row))
      : rows,
    curriedAtCap: r.curried && leg === 'tm' && legs[key]?.value === 'Unfinished',
  }))
}

/** One segment of the strip, and its tooltip: the whole of what the strip may cut or says shorter. */
export type Segment = { readonly text: string; readonly title: string }

const plain = (text: string): Segment => ({ text, title: text })

/** `run`'s segment: its value, its count and why it stopped, from its rows. */
function segmentOf(legs: ResultLegs, { key, name, rows, curriedAtCap }: Run): Segment {
  const declined = rows.find((row) => row.label === 'declined')
  if (declined !== undefined) return plain(`${name} declined — ${declined.value}`)
  const value = rows.find((row) => row.label === 'value')?.value
  // THE WIDTH GOES LAST, AS `width N` (spec §9's `TM 42 · 18,574 transitions · width 8`): `results.ts`
  // lists it first, as `N cells`, for a table where each row has its label beside it.
  const rest = rows.filter((row) => !['value', 'normal form', 'term so far', 'width'].includes(row.label))
  const cells = legOfKey(key) === 'tm' ? (legs[key] as TmLeg).status.width : null
  const width = cells === null ? [] : [`width ${n(cells)}${isWidthPinned(key) ? ` ${PINNED}` : ''}`]
  const text = [value === undefined ? name : `${name} ${value}`, ...rest.map((row) => row.value), ...width].join(' · ')
  return curriedAtCap ? { text: `${text} · ${CURRIED}`, title: `${text} · ${CURRIED_WHOLE}` } : plain(text)
}

/** One segment for each run (`runsOf`), λ's and those of `entries`. */
export function programSegments(r: ProgramResult | null, entries: readonly ResultEntry[]): Segment[] {
  if (r === null || r.kind === 'error') return []
  if (r.kind === 'no-session') return noSessionRows([...r.diagnostics]).map((row) => plain(row.value))
  const legs = saidOf(r)
  return runsOf(r, entries).map((run) => segmentOf(legs, run))
}

/**
 * One line of the inspector: what it is, and what it says.
 *
 * **A LABEL AND A VALUE, WHERE THE STRIP HAS ONLY A VALUE.** The strip joins facts with ` · ` on one line,
 * so each has to carry its own noun (`width 8`); the inspector has a line per fact and a column for the
 * noun, which is what makes the normal form — the one fact the strip cannot hold — fit.
 *
 * **NOT `results.ts`'S `Row`**, which is of one run: this label says which run the fact is of.
 */
export type InspectorRow = {
  readonly label: string
  readonly value: string
  /**
   * `results.ts`'s own `note`, on the one row that has one: the λ normal form, when it was cut.
   *
   * **IT IS CARRIED BECAUSE THE INSPECTOR PRINTS THAT ROW**, where the strip drops the normal form
   * entirely (spec §9). `results.ts` says why the mark has to come with it: a BYTE cut is a
   * prefix of the real term and honest to show, but a DEPTH cut is not — closing every open paren as the
   * stack unwinds yields well-formed λ that reparses into a DIFFERENT, shorter term. Unmarked, a user
   * reads a wrong answer as the answer. `lambda-pane.ts` marks both cuts for the same reason.
   */
  readonly note?: string
}

/**
 * The program's rows for the inspector (spec §9) — `results.ts`'s own rows: the compression into segments is the
 * STRIP's special case rather than the other way round. The normal-form text the strip leaves out is here.
 *
 * **WHAT TO DO ABOUT A CURRIED TM AT A CAP IS THE LAST ROW, AWAY FROM THE TM'S OTHERS**: not every program has it, and a
 * run taken on to its end loses it, so anywhere else it would move the rows under it.
 */
export function programRows(r: ProgramResult | null, entries: readonly ResultEntry[]): InspectorRow[] {
  if (r === null || r.kind === 'error') return []
  if (r.kind === 'no-session') return noSessionRows([...r.diagnostics])
  const runs = runsOf(r, entries)
  const lines = runs.flatMap(({ name, rows }) => rows.map((row) => ({ ...row, label: `${name} ${row.label}` })))
  if (!runs.some((run) => run.curriedAtCap)) return lines
  return [...lines, { label: `${LEG_NAME.tm} ${CURRYING_SETTING}`, value: CURRIED_WHOLE }]
}

/**
 * What draws each of the two shapes, `programSegments` and `programRows`, rather than two arrays.
 *
 * **BECAUSE `show` RUNS ON EVERY RECORDED FRAME DURING PLAYBACK**, and each shape costs a walk of
 * `results.ts`'s builders. Handing over both would pay for the one the mode is not showing, on every
 * frame, forever; the renderer calls exactly one of these.
 */
export type Lines = {
  segments(r: ProgramResult | null, entries: readonly ResultEntry[]): readonly Segment[]
  rows(r: ProgramResult | null, entries: readonly ResultEntry[]): readonly InspectorRow[]
}

/**
 * The strip's readout half. `show` rewrites the element only when what it would show changed — it runs on
 * every frame during playback.
 *
 * **THE STRIP'S LINE CAN BE OPENED, TO BE READ WHOLE** (`strip-toggle.ts`), by a click in `bar`, the row it is in. A
 * worker error and the inspector's rows are never cut, so neither can.
 */
export function createReadout(
  host: HTMLElement,
  bar: HTMLElement = host,
): {
  /** Which readout this is drawing — spec §9's `readout` switch. */
  setMode(next: ReadoutSwitch): void
  show(program: ProgramResult | null, lines: Lines, entries: readonly ResultEntry[]): void
} {
  let rendered = ''
  let mode: ReadoutSwitch = 'strip'
  const toggle = createStripToggle(host, bar)
  return {
    setMode(next) {
      if (next === mode) return
      mode = next
      // **NO `rendered` RESET HERE, AND THE ABSENCE IS DELIBERATE.** A switch must repaint even when the
      // facts did not change, and it cannot fail to: the key below is PREFIXED per mode (`s`/`i`), so the
      // two key spaces are disjoint and a mode change always produces a key the last render did not write.
      // A reset here would be a second mechanism for one fact.
    },
    show(program, lines, entries) {
      // **WHETHER THIS LINE DESCRIBES A PROGRAM, SO THE STYLESHEET CAN TELL.** `#results[data-state]` is the
      // PROGRAM's compile state (spec §9), and the rule that dims a running compile hangs off the same element; a
      // call with no program yet, as the first frames of the program's own run make, has no readout for the dim to
      // grey. `style.css` scopes the dim to `[data-describes="program"]`.
      //
      // **ABOVE EVERY EARLY RETURN**, so no return can leave the attribute unwritten or stale: below the
      // `error` arm's, a `'none'` would survive into a program error, and a recompile under it would not dim.
      //
      // COMPARED BEFORE IT IS WRITTEN, because `show` runs on every frame during playback and an
      // unconditional attribute write is a style invalidation per frame for a value that almost never
      // changes.
      const describes = program === null ? 'none' : 'program'
      if (host.dataset.describes !== describes) host.dataset.describes = describes
      if (program?.kind === 'error') {
        if (rendered === '\x00error') return
        rendered = '\x00error'
        toggle.offer(false)
        showWorkerError(host, program.error)
        return
      }
      // RESOLVED ONCE, NOT TWICE. `Lines`' own doc argues the pair exists so the renderer pays for one
      // shape rather than both; calling the chosen one again below to render it would pay for it twice on
      // every frame that changed.
      const rows = mode === 'inspector' ? lines.rows(program, entries) : []
      const segments = mode === 'strip' ? lines.segments(program, entries) : []
      const key =
        mode === 'strip'
          ? `s\x02${segments.map((s) => s.title).join('\x01')}`
          : `i\x02${rows.map((r) => `${r.label}\x00${r.value}\x00${r.note ?? ''}`).join('\x01')}`
      if (key === rendered) return
      rendered = key
      toggle.offer(segments.length > 0)
      if (mode === 'inspector') {
        host.replaceChildren(
          ...rows.map((r) => {
            const el = document.createElement('div')
            el.className = 'row'
            const label = document.createElement('span')
            label.className = 'row-label'
            label.textContent = r.label
            const value = document.createElement('span')
            value.className = 'row-value'
            value.textContent = r.value
            el.append(label, value)
            // THE CUT IS SHOWN, NOT HIDDEN — see `InspectorRow.note`.
            if (r.note !== undefined) {
              const note = document.createElement('span')
              note.className = 'row-note'
              note.textContent = r.note
              el.append(note)
            }
            return el
          }),
        )
        return
      }
      host.replaceChildren(
        ...segments.flatMap((s, i) => {
          const el = document.createElement('span')
          el.className = 'segment'
          el.textContent = s.text
          // THE TOOLTIP IS ON THE SEGMENT, NOT ON `#results`, where it would become the description of the button the
          // line is. Here it is what it is for: the whole text of a segment the stylesheet may have cut.
          el.title = s.title
          // A SPACE BETWEEN TWO SEGMENTS, which the strip draws as one line of text: without it the line would be read
          // out, and copied, with one's last word joined to the next one's first.
          return i === 0 ? [el] : [' ', el]
        }),
      )
    },
  }
}
