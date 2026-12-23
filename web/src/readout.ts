import { showWorkerError } from './banner'
import { legOfKey } from './flag-keys'
import { n } from './format'
import { LEG_NAME, LEGS } from './legs'
import { CURRYING_NAME, CURRYING_SETTING } from './lsp-protocol'
import type { ResultLegs, TmLeg } from './protocol'
import { noSessionRows, orderedResultKeys, type Row, resultRows } from './results'
import { createStripToggle } from './strip-toggle'
import type { Diagnostic } from './types'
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
      /** The reply's own `pinned`: whether a TM leg's width is the user's choice, which every TM width shown marks. */
      readonly pinned: boolean
      /** The reply's own `curried`: whether the program was lowered curried, which a TM stopped at a cap is told of. */
      readonly curried: boolean
      /** Where compile's rxm run stopped (`LegState.total`): the rxm row counts so far only past it. */
      readonly rxmCompiled: number | null
    }
  | { readonly kind: 'no-session'; readonly diagnostics: readonly Diagnostic[] }
  | { readonly kind: 'error'; readonly error: unknown }

/**
 * What follows a pinned TM width, in the strip and the inspector (the TM width design, decision 23). With no TM view
 * open there is no width box, so without it a pinned width would read as auto's fit, and a pinned run's overflow
 * fault would point at a control the page does not show.
 */
const PINNED = '(pinned)'

type Result = Extract<ProgramResult, { kind: 'result' }>

/**
 * What to do about a curried program's TM stopped at a cap, in the words of the source view's `functions` choice: as the
 * strip's line ends, and whole, as the inspector and the strip's tooltip have room for it.
 */
const CURRIED = `${CURRYING_NAME.curried} — try “${CURRYING_NAME['all-at-once']}”`
const CURRIED_WHOLE = `${CURRIED} in the source view’s ⋯`

const tmEntry = (legs: ResultLegs): TmLeg | null => {
  for (const key of orderedResultKeys(legs)) {
    if (legOfKey(key) === 'tm') return legs[key] as TmLeg
  }
  return null
}

/**
 * Whether the program was lowered curried and its TM's line says it stopped at a cap, as `results.ts` words the steps of
 * an `Unfinished` TM. **THE STORED RESULT ALONE SAYS IT**, as it does that line: words that went as a `continue` took the
 * run on would move what is after them while the rest of the line still said the same.
 */
const curriedAtCap = (r: Result): boolean => r.curried && tmEntry(r.legs)?.value === 'Unfinished'

/** `results.ts`'s rows for the program, a pinned TM width marked. */
function programResultRows(r: Result): Row[] {
  return resultRows(r.legs, r.rxmCompiled).map((row) =>
    r.pinned && row.leg === LEG_NAME.tm && row.label === 'width' ? { ...row, value: `${row.value} ${PINNED}` } : row,
  )
}

/** One segment of the strip, and its tooltip: the whole of what the strip may cut or says shorter. */
export type Segment = { readonly text: string; readonly title: string }

const plain = (text: string): Segment => ({ text, title: text })

/** One segment per leg: its value, its count and why it stopped, from `results.ts`'s own rows. */
export function programSegments(r: ProgramResult | null): Segment[] {
  if (r === null) return []
  if (r.kind === 'error') return []
  if (r.kind === 'no-session') return noSessionRows([...r.diagnostics]).map((row) => plain(row.value))
  const rows = programResultRows(r)
  const leg = (name: string): Segment => {
    const own = rows.filter((row) => row.leg === name)
    const declined = own.find((row) => row.label === 'declined')
    if (declined !== undefined) return plain(`${name} declined — ${declined.value}`)
    const value = own.find((row) => row.label === 'value')?.value
    // THE WIDTH GOES LAST, AS `width N` (spec §9's `TM 42 · 18,574 transitions · width 8`): `results.ts`
    // lists it first, as `N cells`, for a table where each row has its label beside it.
    const rest = own.filter((row) => !['value', 'normal form', 'term so far', 'width'].includes(row.label))
    const tmWidth = tmEntry(r.legs)?.status.width ?? null
    const width = name === 'TM' && tmWidth !== null ? [`width ${n(tmWidth)}${r.pinned ? ` ${PINNED}` : ''}`] : []
    const text = [value === undefined ? name : `${name} ${value}`, ...rest.map((row) => row.value), ...width].join(
      ' · ',
    )
    if (name !== LEG_NAME.tm || !curriedAtCap(r)) return plain(text)
    return { text: `${text} · ${CURRIED}`, title: `${text} · ${CURRIED_WHOLE}` }
  }
  // ONE SEGMENT PER LEG, IN `LEGS`' ORDER — λ, rxm, TM, clif — named as `LEG_NAME` names them, which is what
  // `results.ts`'s rows are labelled with. **A LEG WITH NO ROWS HAS NO SEGMENT**: CLIF has none while no stepper is
  // built (`clifResultRows`), and its bare name would say nothing.
  return LEGS.filter((l) => rows.some((row) => row.leg === LEG_NAME[l])).map((l) => leg(LEG_NAME[l]))
}

/**
 * One line of the inspector: what it is, and what it says.
 *
 * **A LABEL AND A VALUE, WHERE THE STRIP HAS ONLY A VALUE.** The strip joins facts with ` · ` on one line,
 * so each has to carry its own noun (`width 8`); the inspector has a line per fact and a column for the
 * noun, which is what makes the normal form — the one fact the strip cannot hold — fit.
 *
 * **`InspectorRow`, NOT `Row`**: `results.ts` already exports a `Row`, with a `leg` and an optional `note`,
 * and two types called `Row` in one import graph is the kind of collision a reader resolves by guessing.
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
export function programRows(r: ProgramResult | null): InspectorRow[] {
  if (r === null || r.kind === 'error') return []
  if (r.kind === 'no-session')
    return noSessionRows([...r.diagnostics]).map((row) => ({ label: row.label, value: row.value }))
  const rows = programResultRows(r)
  if (curriedAtCap(r)) rows.push({ leg: LEG_NAME.tm, label: CURRYING_SETTING, value: CURRIED_WHOLE })
  return rows.map((row) => ({
    label: `${row.leg} ${row.label}`,
    value: row.value,
    ...(row.note === undefined ? {} : { note: row.note }),
  }))
}

/**
 * The two shapes a readout can draw, as THUNKS rather than two arrays.
 *
 * **BECAUSE `show` RUNS ON EVERY RECORDED FRAME DURING PLAYBACK**, and each shape costs a walk of
 * `results.ts`'s builders. Handing over both would pay for the one the mode is not showing, on every
 * frame, forever; a thunk pair costs two closures and the renderer calls exactly one of them.
 */
export type Lines = {
  segments(): readonly Segment[]
  rows(): readonly InspectorRow[]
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
  show(program: ProgramResult | null, lines: Lines): void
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
    show(program, lines) {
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
      // RESOLVED ONCE, NOT TWICE. `Lines`' own doc argues the thunks exist so the renderer pays for one
      // shape rather than both; calling the chosen one again below to render it would pay for it twice on
      // every frame that changed.
      const rows = mode === 'inspector' ? lines.rows() : []
      const segments = mode === 'strip' ? lines.segments() : []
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
