import type { Example } from './examples'
import { HIDDEN_EMPTY, type HiddenRow, type HiddenViews } from './hidden-views'
import { HEADER_ORDER, KIND_WORD } from './layout'
import type { PaneKind } from './panes'
import { PRESETS, type Preset, presetOf, type Switches } from './workspace'

/**
 * THE APP HEADER'S MENUS — the workspace menu and settings (Plan 7 part 2 spec §6), `examples ▾` (part 6a
 * spec §4.2) and `about ▾` (the about pages design §5). Each is a native popover beside the button that opens
 * it, declared in `index.html` so the pre-paint script and the skin selects need no change; this module wires
 * what markup cannot. The `views` toggles (the view layouts spec §6) are the header's one group that is not a menu, and
 * a narrow window puts them in the workspace menu (`main.ts`'s `placeToggles`).
 */

/**
 * The popover wiring every header menu and `share`'s popover share: the invoker relationship, `aria-expanded` kept
 * true to the popover's state, and an optional rebuild on open. **EACH IS A DISCLOSURE, NOT AN ARIA `menu`**, as Plan 7
 * part 6a spec §6 has `share`: its popover holds no menu items, so its button claims no `aria-haspopup`, which would
 * have a screen reader announce a menu and its arrow keys. `view-header.ts`'s `viewHeader` and `viewMenu` each keep
 * their own copy of the pattern.
 */
export function wireMenu(button: HTMLButtonElement, menu: HTMLElement, onOpen?: () => void): void {
  button.popoverTargetElement = menu
  menu.addEventListener('beforetoggle', (e) => {
    const open = e.newState === 'open'
    button.setAttribute('aria-expanded', String(open))
    if (!open) return
    onOpen?.()
    const first = menu.querySelector<HTMLElement>('a[href], button:not([disabled]), select')
    if (first !== null) first.autofocus = true
  })
}

/**
 * Fill `hidden ▾`'s popover with `views`: a title over a list for each group, **PARKED VIEWS** and **REMEMBERED
 * ARRANGEMENTS**, each list named by its title, and a group with no row saying so in a row of its own (`HIDDEN_EMPTY`),
 * so the list never opens on a title over nothing.
 *
 * **TEXT, AND NOTHING TO PRESS**: the list says what is kept, and showing a view stays the toggles' work. So the
 * popover holds no control, `wireMenu` finds none to give the focus to, and the focus stays on `hidden ▾` while it is
 * open; Escape or a press elsewhere closes it, as it closes every header popover.
 */
export function hiddenViewsList(menu: HTMLElement, views: HiddenViews): void {
  const group = (key: keyof HiddenViews, title: string): HTMLElement[] => {
    const heading = document.createElement('p')
    heading.className = 'hidden-views-title'
    heading.id = `hidden-views-${key}`
    heading.textContent = title
    const list = document.createElement('ul')
    list.className = 'hidden-views-list'
    list.dataset.group = key
    list.setAttribute('aria-labelledby', heading.id)
    const rows: readonly HiddenRow[] = views[key]
    if (rows.length === 0) {
      const none = document.createElement('li')
      none.className = 'hidden-views-none'
      none.textContent = HIDDEN_EMPTY[key]
      list.append(none)
    }
    for (const row of rows) {
      const item = document.createElement('li')
      const name = document.createElement('span')
      name.className = 'hidden-views-name'
      name.textContent = row.name
      item.append(name)
      if (row.where !== null) {
        const where = document.createElement('span')
        where.className = 'hidden-views-where'
        where.textContent = row.where
        item.append(' ', where)
      }
      list.append(item)
    }
    return [heading, list]
  }
  menu.replaceChildren(...group('parked', 'parked views'), ...group('remembered', 'remembered arrangements'))
}

/** The workspace menu's name for a preset — and `custom` when the switches match none (spec §4). */
export function presetName(p: Preset | null): string {
  if (p === null) return 'custom'
  return { explorer: 'Explorer', debugger: 'Debugger', stage: 'Stage' }[p]
}

/**
 * Fill `examples ▾`'s menu: one item per example, in the manifest's order, each its title over its one-line description
 * (Plan 7 part 6a spec §4.2). Picking one closes the menu before `pick` runs, as every header menu's item does.
 *
 * **NAMED BY `aria-label`, AS THE VIEW MENU'S TWO-LINE ITEMS ARE** (`view-header.ts`'s `item`): built from the content,
 * the name would join the two spans with a space only while they are not `display: inline`, which is a rule about the
 * stylesheet rather than about the item.
 */
export function exampleItems(menu: HTMLElement, examples: readonly Example[], pick: (e: Example) => void): void {
  menu.replaceChildren(
    ...examples.map((example) => {
      const b = document.createElement('button')
      b.type = 'button'
      b.className = 'example'
      b.dataset.example = example.id
      b.setAttribute('aria-label', `${example.title} ${example.description}`)
      const title = document.createElement('span')
      title.className = 'example-title'
      title.textContent = example.title
      const description = document.createElement('span')
      description.className = 'example-description'
      description.textContent = example.description
      b.append(title, description)
      b.addEventListener('click', () => {
        menu.hidePopover()
        pick(example)
      })
      return b
    }),
  )
}

/** One switch in the workspace menu: what it is called, and the words its two values go by (spec §4). */
export type SwitchRow = {
  readonly key: keyof Switches
  readonly label: string
  readonly options: readonly { readonly value: string; readonly label: string }[]
}

/**
 * The three switches, in spec §4's table order, with §4's words.
 *
 * **THE TABLE IS THE ORDER AND THE WORDING, AND IT IS DATA RATHER THAN THREE HAND-BUILT SECTIONS.** A
 * switch is a two-way choice whose values already have names the spec fixed; writing each one out would be
 * three copies of one shape, and the copy is where a fourth switch would be forgotten.
 *
 * **`value` IS `string` AND NOT `Switches[K]`.** A `SwitchRow` is a row of a table, and a table typed
 * per-row needs a discriminated union of three row types to carry three value unions — for a list whose
 * only consumer immediately writes the value back through `parseSwitches`, which re-narrows it. The
 * narrowing that matters is at the write, and `main.ts`'s menu wiring has it.
 */
export const SWITCH_ROWS: readonly SwitchRow[] = [
  {
    key: 'steps',
    label: 'step controls',
    options: [
      { value: 'view', label: 'in each view' },
      { value: 'bar', label: 'one bar' },
    ],
  },
  {
    key: 'views',
    label: 'views',
    options: [
      { value: 'tiles', label: 'tiles' },
      { value: 'stage', label: 'stage' },
    ],
  },
  {
    key: 'readout',
    label: 'readout',
    options: [
      { value: 'strip', label: 'strip' },
      { value: 'inspector', label: 'inspector' },
    ],
  },
]

/**
 * Fill the workspace menu: the three presets as one choice, the three switches as three two-way choices with
 * the value in force marked, then *reset preset* — which is not there while the workspace is custom (spec §4,
 * §6).
 *
 * **IT IS CALLED ON OPEN AND AGAIN ON EVERY PICK, WITH THE MENU STILL OPEN.** A pick changes which value is
 * marked and may add or remove *reset preset*, so the menu has to repaint under the user's hand — which
 * destroys the button they just clicked.
 *
 * **SO THE FOCUS IS PUT BACK BY IDENTITY, NOT BY ELEMENT.** `data-preset` and `data-switch`+`data-value` are
 * a durable name for a button across a rebuild, exactly as `layout-view.ts`'s divider rescue uses
 * `data-path`/`data-index` across `replaceChildren`.
 *
 * **WHEN THE IDENTITY IS GONE, THE FIRST ITEM TAKES IT** — spec §11's fourth rule, reached here by *reset preset* being
 * removed by a pick that made the workspace custom. `focus-handoff.ts`'s `nearest`, which walks to a remaining control
 * near the departing one, is NOT what answers it: the rebuild remakes every item near *reset preset*, and leaves only
 * the toggles' group a narrow window puts first, at the menu's other end. The first item is the honest answer, the one
 * `wireMenu` autofocuses on open.
 *
 * **`reset` IS THE CALLER'S OWN ELEMENT, NOT ONE BUILT HERE**: `main.ts` holds `#reset-preset` from the markup
 * and wired its click handler once. Rebuilding it per open would need the handler rewired per open, and a menu
 * item that is sometimes a different element is a second thing for a test to select.
 */
export function workspaceItems(
  menu: HTMLElement,
  state: { readonly switches: Switches; readonly reset: HTMLButtonElement; readonly views: HTMLElement },
  on: {
    preset(p: Preset): void
    flip(key: keyof Switches, value: string): void
  },
): void {
  const held = document.activeElement
  // A FOCUS ON A TOGGLE IN `views` IS LEFT WHERE IT IS: the rebuild below does not touch it.
  const identity =
    held instanceof HTMLElement && menu.contains(held) && !state.views.contains(held)
      ? { preset: held.dataset.preset, key: held.dataset.switch, value: held.dataset.value, id: held.id }
      : null

  const button = (label: string, name: string, mark: boolean, run: () => void): HTMLButtonElement => {
    const b = document.createElement('button')
    b.type = 'button'
    b.textContent = label
    // THE NAME SAYS WHICH CHOICE THIS IS, AND THE TOOLTIP CARRIES IT TOO. `controls-gate.test.ts` holds a
    // control's accessible name equal to its visible label or its tooltip; `one bar` on its own is a
    // visible label that does not say what it is one bar OF, so the name is the longer sentence and the
    // tooltip is what makes the two agree.
    b.title = name
    b.setAttribute('aria-label', name)
    if (mark) b.setAttribute('aria-current', 'true')
    b.addEventListener('click', run)
    return b
  }

  const group = (label: string, items: readonly HTMLElement[]): HTMLElement => {
    const g = document.createElement('div')
    g.className = 'menu-group'
    g.setAttribute('role', 'group')
    g.setAttribute('aria-label', label)
    g.append(...items)
    return g
  }

  const now = presetOf(state.switches)
  const presets = group(
    'preset',
    (Object.keys(PRESETS) as Preset[]).map((p) => {
      const b = button(presetName(p), `preset — ${presetName(p)}`, p === now, () => on.preset(p))
      b.dataset.preset = p
      return b
    }),
  )

  const switches = SWITCH_ROWS.map((row) =>
    group(
      row.label,
      row.options.map((o) => {
        const b = button(o.label, `${row.label} — ${o.label}`, state.switches[row.key] === o.value, () =>
          on.flip(row.key, o.value),
        )
        b.dataset.switch = row.key
        b.dataset.value = o.value
        return b
      }),
    ),
  )

  // **`views`, THE `views` TOGGLES' GROUP, IS NEVER REBUILT**, and stays first where a narrow window has put it in this
  // menu: its buttons are the header's own, and a rebuild would cost them their listeners, the CLIF toggle's intent
  // listener among them, their state and a focus a press left on one. Nor is it put in the menu here, where it is not:
  // `main.ts`'s `placeToggles` places it by the window's width.
  for (const node of [...menu.childNodes]) if (node !== state.views) node.remove()
  menu.append(presets, ...switches)
  // **REMOVED, NOT DISABLED, WHILE THE WORKSPACE IS CUSTOM** (umbrella §4 rule 4): there is no preset for
  // it to restore, so it can never apply in this state — choosing a preset is the way back.
  if (now !== null) menu.append(state.reset)

  if (identity === null) return
  const back =
    identity.preset !== undefined
      ? menu.querySelector<HTMLElement>(`[data-preset="${identity.preset}"]`)
      : identity.key !== undefined
        ? menu.querySelector<HTMLElement>(`[data-switch="${identity.key}"][data-value="${identity.value}"]`)
        : identity.id === ''
          ? null
          : menu.querySelector<HTMLElement>(`#${identity.id}`)
  if (back !== null) back.focus()
  else menu.querySelector<HTMLElement>('button:not([disabled])')?.focus()
}

/**
 * The window too narrow for the `views` toggles in the header, as the media query that says so: 40rem wide or
 * narrower, which is 640 px at a browser's default text size (the view layouts spec §6.1). There they are in the
 * workspace menu.
 *
 * **THREE PLACES SAY THIS WIDTH, AND NONE CAN READ ANOTHER.** `main.ts` places the group by this query, in the header
 * or first in the workspace menu. `style.css` has a media rule of the same width that keeps a group still in the
 * header off the page, for the paint before `main.ts` runs, and a stylesheet imports nothing. `help.html` tells a
 * reader the width in pixels. `tests/node/app-header.test.ts` reads the rule and the page and holds each to this, and
 * `tests/browser/view-toggles-narrow.test.ts` holds the group's place and the rule to the same last pixel.
 */
export const NARROW_WINDOW_REM = 40
export const NARROW_WINDOW = `(max-width: ${NARROW_WINDOW_REM}rem)`

/**
 * The header's `views` toggles — the view layouts spec §6: one button a kind, in `HEADER_ORDER`, pressed where the tree
 * on screen holds a view of that kind. `pick` is handed the kind a press asks to add or remove; `sync` is called with
 * the kinds on screen whenever they may have changed.
 *
 * **THE BUTTONS ARE IN THE PAGE AS IT IS BUILT, AND THIS ADOPTS THEM.** `view-toggle-markup.ts` writes them from
 * `HEADER_ORDER` and `KIND_WORD`, so they hold their place from the first paint, as not pressed, which is true of a
 * page with no view built yet.
 *
 * **THE NAME IS THE LABEL, AND THE TOOLTIP SAYS WHAT A PRESS DOES** (umbrella §4 rule 1). `source`, `λ`, `rxm`, `TM`
 * and `clif` are words a reader says, so each is its button's name, in a group named `show`, and `aria-pressed` carries
 * its state. The tooltip is `toggleTitle`'s: what a press does, *hide the TM view*, *show the TM view*, or with `count`
 * saying two views of the kind, *hide the 2 TM views*, and for rxm and CLIF a line saying what the view is.
 *
 * **THE LAST PRESSED BUTTON IS DISABLED, AND ITS TOOLTIP IS THE REASON** (rule 4): it could apply and cannot now,
 * since one view stays, or one kind of view where it stands for several (`toggleSentence`). `aria-description` says
 * the same to a reader who does not hover.
 *
 * **`sync` IS HANDED HOW MANY VIEWS EACH TOGGLE STANDS FOR**, since the kinds on screen do not say: `count(kind)` is
 * the views of the kind a press would hide, or would show (`main.ts`'s `viewsOfKind`).
 *
 * **DISABLED BY `aria-disabled`, AND NOT BY THE `disabled` ATTRIBUTE, SO IT KEEPS THE FOCUS IT HAS.** A view key hides
 * views while the focus is on a toggle, and the toggle left pressed alone is that one or another. A button that says
 * it is disabled this way still takes a press, so `pick` is handed the press like any other and answers it: `main.ts`
 * says the tooltip's words on the notice line, as it does for the toggle key.
 *
 * **UPDATED IN PLACE**: a press must not cost the button its focus, and a rebuild would.
 */
export function viewToggles(
  group: HTMLElement,
  pick: (kind: PaneKind) => void,
): { sync(shown: readonly PaneKind[], count: (kind: PaneKind) => number): void } {
  const buttons = HEADER_ORDER.map((kind) => {
    // `data-shows`, NOT `data-kind`: that one is a view host's (`pane-host.ts`), and `[data-kind="lambda"]` is how the
    // page's λ views are counted.
    const b = group.querySelector<HTMLButtonElement>(`button.view-toggle[data-shows="${kind}"]`)
    if (b === null) throw new Error(`the page has no views toggle for ${kind}`)
    b.addEventListener('click', () => pick(kind))
    return b
  })
  return {
    sync(shown: readonly PaneKind[], count: (kind: PaneKind) => number): void {
      for (const b of buttons) {
        const kind = b.dataset.shows as PaneKind
        const pressed = shown.includes(kind)
        const only = pressed && shown.length === 1
        b.setAttribute('aria-pressed', String(pressed))
        if (only) b.setAttribute('aria-disabled', 'true')
        else b.removeAttribute('aria-disabled')
        const says = toggleTitle(kind, count(kind), only ? 'only' : pressed ? 'shown' : 'hidden')
        if (b.title !== says) b.title = says
        if (only) b.setAttribute('aria-description', says)
        else b.removeAttribute('aria-description')
      }
    },
  }
}

/**
 * What a `views` toggle says of the `count` views of `kind` it stands for — the view layouts spec §6: what a press
 * does where the kind is `shown` or `hidden`, and where it is the `only` kind shown, why a press does nothing.
 *
 * | `count` | `shown` | `hidden` | `only` |
 * | --- | --- | --- | --- |
 * | 1 | hide the TM view | show the TM view | the TM view is the only one shown — one view stays |
 * | 2 | hide the 2 TM views | show the 2 TM views | the 2 TM views are the only ones shown — one kind of view stays |
 *
 * **A TOGGLE ACTS ON EVERY VIEW OF ITS KIND, SO ITS SENTENCE COUNTS THEM.**
 *
 * **AND WHAT STAYS IS ONE VIEW OF ONE, AND ONE KIND OF VIEW OF SEVERAL**: *one view stays* would be said of two views
 * that both stay.
 *
 * **THE ONE PLACE THE SENTENCE IS BUILT.** The tooltip's first line (`toggleTitle`) and the notice line's answer to a
 * refused press or key (`main.ts`'s `toggleView`) are the same words.
 */
export function toggleSentence(kind: PaneKind, count: number, state: 'shown' | 'hidden' | 'only'): string {
  const several = count > 1
  const views = several ? `the ${count} ${KIND_WORD[kind]} views` : `the ${KIND_WORD[kind]} view`
  if (state === 'only')
    return several
      ? `${views} are the only ones shown — one kind of view stays`
      : `${views} is the only one shown — one view stays`
  return `${state === 'shown' ? 'hide' : 'show'} ${views}`
}

/**
 * What a kind's word does not say, as the second line of its toggle's tooltip, or `null`. `rxm` is redextape's own name
 * for its register machine (`tm::rxm::Program`), so no reader knows it on sight, and `CLIF` is Cranelift's, which a
 * reader who has not built with Cranelift does not. **`help.html` SAYS WHAT THE VIEW IS
 * TOO** and cannot import this: `tests/node/app-header.test.ts` checks that the page holds each clause of it.
 */
export const KIND_GLOSS: Readonly<Record<PaneKind, string | null>> = {
  source: null,
  rxm: "redextape's register machine: the IR between the source and the Turing machine",
  lambda: null,
  tm: null,
  clif: "Cranelift's IR: what the native backends build from the rxm program",
  asm: 'the emitted machine code, stepped one CPU instruction at a time',
  llvm:
    "the module the LLVM backend builds, before LLVM's passes, for x86-64 Linux, written by redextape and held in CI" +
    " to LLVM's own print",
}

/** A `views` toggle's tooltip: `toggleSentence`'s words, then its kind's `KIND_GLOSS` line where it has one. */
export function toggleTitle(kind: PaneKind, count: number, state: 'shown' | 'hidden' | 'only'): string {
  const says = toggleSentence(kind, count, state)
  const gloss = KIND_GLOSS[kind]
  return gloss === null ? says : `${says}\n${gloss}`
}

/**
 * The kinds on screen as a sentence for the live region, in the header's order whatever order they are handed in:
 * `showing source and TM`, `showing source, λ, TM and rxm`.
 */
export function shownSentence(shown: readonly PaneKind[]): string {
  const words = HEADER_ORDER.filter((k) => shown.includes(k)).map((k) => KIND_WORD[k])
  const last = words.pop()
  return words.length === 0 ? `showing ${last}` : `showing ${words.join(', ')} and ${last}`
}
