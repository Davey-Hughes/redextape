import { watchIntent } from './clif-intent'
import { handOff, nearest } from './focus-handoff'
import { type IconName, icon } from './icons'
import { type Dir, MOVE_DIRECTIONS, type MoveDirection } from './layout'
import { LEG_NAME } from './legs'
import { LANGUAGE_NAME, type LanguageId } from './lsp-protocol'
import type { PaneChoice, SplitChoices } from './pane-chrome'
import { splitKinds, titleChoices, type ViewKind } from './panes'

/**
 * A VIEW'S HEADER — Plan 7 part 2 spec §7. Left to right: the title, which is the selector; the step controls; the
 * view's actions (`⋯`, `✕`).
 *
 * **THE TITLE IS THE SELECTOR.** It says what the view shows — `λ`, `TM` — and opening it is how to show something
 * else. A `shows` select listing the kinds would read as a trivial choice while picking another kind rebuilds the
 * whole view.
 *
 * **THE `<h2>` IS THE TITLE'S CONTAINER.** A view is a section with a heading: the heading is what a
 * screen-reader user jumps between views by, and the title, which says what the view shows, is its text.
 *
 * **A PICK IS REPORTED, NOT PERFORMED.** `onPick` is `PaneEvents.pick`, and `pane-host.ts` decides what a
 * pick across kinds does (it rebuilds the view in place). This module knows nothing about the tree.
 */

export type ViewHeader = {
  readonly el: HTMLElement
  /** Where the step controls mount — each view's own, while the `steps` switch is `view`. */
  readonly steps: HTMLElement
  /** Where the view's actions mount: its own first, then `⋯` and `✕` — the umbrella's header order. */
  readonly actions: HTMLElement
  /**
   * Whether the step slot is in the header at all — spec §8's `steps` switch.
   *
   * **THE SLOT LEAVES THE DOM, IT IS NOT HIDDEN** (`PaneView.setStepsShown`'s own doc), and taking it out
   * from under a keyboard user is spec §11's fourth rule — which is why this is the setter and not a
   * class on the header.
   */
  setStepsShown(shown: boolean): void
}

/**
 * Unique ids for the title menus, so each title's `aria-controls` names exactly one menu — per module, because
 * every λ, TM and rxm view on the page builds one.
 */
let menuSeq = 0

/** The `<header>`, its heading, and the two slots — shared by `viewHeader` and `sourceViewHeader`. */
function frame(): { el: HTMLElement; heading: HTMLElement; steps: HTMLElement; actions: HTMLElement } {
  const el = document.createElement('header')
  el.className = 'view-header'
  const heading = document.createElement('h2')
  heading.className = 'view-title-heading'
  const steps = document.createElement('div')
  steps.className = 'view-steps'
  const actions = document.createElement('div')
  actions.className = 'view-actions'
  el.append(heading, steps, actions)
  return { el, heading, steps, actions }
}

/**
 * The header of a view of `kind`, whose title names that kind and whose menu lists every kind, `kind`'s marked.
 *
 * **THE TITLE IS FIXED AT CONSTRUCTION, BECAUSE A VIEW'S KIND IS.** A pick of another kind replaces the view
 * (`pane-host.ts`'s `pick`), so no title here ever has to change what it says, and nothing repaints it.
 */
export function viewHeader(kind: ViewKind, onPick: (kind: ViewKind) => void): ViewHeader {
  const { el, heading, steps, actions } = frame()

  const menu = document.createElement('div')
  menu.className = 'view-title-menu'
  menu.id = `view-title-menu-${menuSeq++}`
  menu.popover = 'auto'

  const button = document.createElement('button')
  button.type = 'button'
  button.className = 'view-title'
  button.title = 'choose what this view shows'
  // A DISCLOSURE, NOT A MENU BUTTON: its popover's choices are plain buttons with no arrow keys between them, and
  // `aria-haspopup` would have a screen reader announce a menu and its arrow keys.
  button.setAttribute('aria-controls', menu.id)
  // STATED FROM CONSTRUCTION, NOT FROM THE FIRST TOGGLE: a disclosure with no `aria-expanded` announces as a
  // plain button to the reader who most needs to know it opens something.
  button.setAttribute('aria-expanded', 'false')
  button.popoverTargetElement = menu
  // THE KIND UNDER THE KEY ITS MENU'S ITEMS CARRY ONE BY, which is what tests pick and read by.
  button.dataset.binding = kind
  const buttonText = document.createElement('span')
  buttonText.className = 'view-title-text'
  buttonText.textContent = LEG_NAME[kind]
  // THE FULL TITLE IN A `title` TOO, for the pointer user whose narrow view cuts it with an ellipsis (`style.css`'s
  // `.view-title-text`); the text itself stays whole in the document, which is where the name comes from.
  buttonText.title = LEG_NAME[kind]
  const caret = icon('disclose')
  caret.classList.add('view-title-caret')
  button.append(buttonText, caret)
  heading.append(button)
  heading.after(menu)

  let stepsShown = true

  // BUILT ONCE: the list is every kind, and which is this view's never changes. The first item takes `autofocus`, which
  // the popover's own show steps honour each time it opens; `.focus()` would run while it is still `display: none`.
  const items = titleChoices(kind).map(({ kind: k, name, current }) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.textContent = name
    b.dataset.binding = k
    if (current) b.setAttribute('aria-current', 'true')
    // **A PICK OF THIS VIEW'S OWN KIND IS STILL REPORTED**, and `pane-host.ts` answers it with nothing: the menu has
    // closed, and the focus has gone back to the title that opened it.
    b.addEventListener('click', () => {
      menu.hidePopover()
      onPick(k)
    })
    return b
  })
  menu.append(...items)
  const first = items[0]
  if (first !== undefined) first.autofocus = true
  menu.addEventListener('beforetoggle', (e) => {
    button.setAttribute('aria-expanded', String(e.newState === 'open'))
  })

  return {
    el,
    steps,
    actions,
    setStepsShown(shown: boolean): void {
      if (shown === stepsShown) return
      stepsShown = shown
      if (shown) {
        // BEFORE THE ACTIONS, so the header keeps spec §7's order: title · step controls · ⋯ · ✕.
        el.insertBefore(steps, actions)
        return
      }
      // A CONTROL REMOVED BY A STATE CHANGE MUST NOT TAKE THE FOCUS WITH IT — spec §11's fourth rule, the
      // same rule the continue button already follows, applied to a whole SLOT rather than one button
      // (`focus-handoff.ts`). Reached by a user standing on `▶` when an opened link moves the `steps`
      // switch (`main.ts`'s `showWorkspace`): without this, focus falls to `<body>`.
      handOff(steps, nearest(el, steps))
      steps.remove()
    },
  }
}

export type SourceViewHeader = {
  readonly el: HTMLElement
  readonly actions: HTMLElement
  /**
   * Say after the title that the program is in `language`, as `source · rxC`. **redextape IS NOT SAID**: the app is its
   * own, and a program in it has the title the views' toggles and the notices call the view by.
   */
  setLanguage(language: LanguageId): void
}

/**
 * The source view's header: its title, `source`, as plain text — there is one editor and nothing to pick.
 *
 * **THE LANGUAGE IS BESIDE THE TITLE AND NOT IN IT**: a label, chosen in `examples ▾`, and the first thing to give way
 * where the header has no room (`style.css`'s `.view-title-language`).
 */
export function sourceViewHeader(): SourceViewHeader {
  const { el, heading, steps, actions } = frame()
  steps.remove()
  const title = document.createElement('span')
  title.className = 'view-title'
  title.textContent = 'source'
  heading.append(title)
  const language = document.createElement('span')
  language.className = 'view-title-language'
  const name = document.createElement('span')
  language.append(name)
  return {
    el,
    actions,
    setLanguage(now: LanguageId): void {
      if (now === 'redextape') {
        language.remove()
        return
      }
      name.textContent = ` · ${LANGUAGE_NAME[now]}`
      // WHOLE IN A TOOLTIP, for the pointer user whose narrow view cuts it.
      name.title = `source · ${LANGUAGE_NAME[now]}`
      heading.append(language)
    },
  }
}

export type ViewMenu = {
  /**
   * Whether `✕` applies (not on the last view), and whether the views are tiled: the split items and the move items
   * apply only there, the split items on a view that has them (not the source view).
   */
  setLayout(canClose: boolean, tiled: boolean): void
  /** Bring the items up to date with what the view holds: `format` goes with the document's language. */
  sync(): void
  /** Call `run` each time the menu opens. */
  onOpen(run: () => void): void
  /**
   * Add a display setting that is on or off at the menu's end, built as "expand all" is, and mount `⋯` if it was not.
   * For a setting the view can read only once its own constructor has run: a `MachineViewChrome` view's, whose menu
   * the chrome builds before the view's fields exist. Opening the menu puts the check in step with `check.on()`; the
   * `sync` returned does it at once, for a setting that can change from elsewhere while the menu is open. `visible` is
   * `addGroup`'s.
   */
  addCheck(
    className: string,
    label: string,
    check: DisplayCheck,
    visible?: () => boolean,
  ): { readonly sync: () => void }
  /**
   * Add a mutually exclusive setting group at the menu's end, optionally gated by `visible` so inapplicable groups
   * leave the DOM when the view's config changes.
   */
  addGroup(group: DisplayGroup, visible?: () => boolean): { readonly sync: () => void }
  /** Add a group of settings that can be set or left out, at the menu's end. */
  addToggles(group: ToggleGroup): { readonly sync: () => void }
  /** Add `el`, a control of its own, at the menu's end. `sync` and `visible` are `addCheck`'s. */
  addControl(el: HTMLElement, sync: () => void, visible?: () => boolean): { readonly sync: () => void }
}

/**
 * A setting that can be set to one of its choices, or left out and so at its default: one flag of a view's flags line.
 *
 * **A `group` OF TOGGLE BUTTONS**, each a Tab stop, where `DisplayGroup` is a `radiogroup`: a radio cannot be unset,
 * and a second press of the choice set takes it out.
 */
export type ToggleGroup = {
  readonly label: string
  /**
   * `hint` is what the choice gives, its tooltip and its description, or `''` for none. `intent` is called as the
   * choice looks about to be pressed (`watchIntent`).
   */
  readonly choices: readonly {
    readonly value: string
    readonly label: string
    readonly hint: string
    readonly intent?: (() => void) | undefined
  }[]
  /** The choice set, or `''` while the setting is left out. */
  readonly set: () => string
  /** The choice in force where none is set, which is marked `default`. */
  readonly fallback: () => string
  /** A choice was pressed: `null` for the one set, which is to be left out from now on. */
  readonly press: (value: string | null) => void
}

/** One group of mutually exclusive settings in a view's `⋯` menu — `layout: code | outline`. */
export type DisplayGroup = {
  readonly label: string
  readonly choices: readonly {
    readonly value: string
    readonly label: string
    /** Why this choice cannot be made now, or `null` when it can — umbrella rule 4's disabled-with-its-reason. */
    readonly disabled?: () => string | null
    /** What a press of this choice does now beyond choosing it, or `null` for nothing: said while it can be made. */
    readonly hint?: () => string | null
  }[]
  readonly current: () => string
  readonly pick: (value: string) => void
  /** Why no choice in the group can be made now — every choice disabled, with this reason — or `null`. */
  readonly disabled?: () => string | null
  /**
   * What the group sets, described to a screen reader alone where its visible label says too little: the group's
   * `aria-description`. Fixed for the group's life.
   */
  readonly description?: string
}

/**
 * A λ view's display settings in its `⋯` menu: its groups, "expand all", and "reset folds".
 *
 * **EACH GROUP IS A `radiogroup` OF `radio`s, NOT `menuitemradio`s** (Plan 7 part 4 spec §5.1's "radio items").
 * This popover is not a `role="menu"` — none of its other items is a `menuitem` either — and a menu item
 * outside a menu is not valid ARIA; a radio is valid anywhere. `radioGroup` builds each one. "expand all" is a
 * `checkbox`, not a `menuitemcheckbox`, for the same reason: the radio's two-state sibling.
 */
export type DisplayMenu = {
  readonly groups: readonly DisplayGroup[]
  /** Whether every subterm but a chip is open (`Folds.expandAll`), and setting it. "reset folds" turns it off. */
  readonly expandAll: DisplayCheck
  readonly reset: () => void
}

/** A display setting that is on or off, and setting it: "expand all", a CLIF view's "compact". */
export type DisplayCheck = {
  readonly on: () => boolean
  readonly set: (on: boolean) => void
  /** What the setting does, its tooltip and its description: true with it on and with it off. */
  readonly hint?: string
  /** Whether a line parts it from the group above it, whose last choice it would otherwise read as. */
  readonly apart?: boolean
}

/**
 * One setting's choices as a radio group: a `radiogroup` named by the setting, a `radio` per choice, and
 * `aria-checked` on the one in force. The caller places `el` and gives it its class.
 *
 * **THE WAI-ARIA RADIO GROUP'S KEYS, BECAUSE THE ROLE PROMISES THEM TO A READER.** The group is one tab
 * stop, on the checked choice (a roving `tabindex`), so Tab passes a setting rather than walking its
 * choices; ←/→ and ↑/↓ move to the next or previous choice and check it, wrapping at either end. A click,
 * Enter or Space checks the choice it lands on, as the button it is.
 *
 * `sync` puts the choices in step with `current()`. A choice made here syncs itself; a caller whose
 * setting can change from elsewhere calls it before the group is next seen.
 *
 * **A CHOICE THAT CANNOT BE MADE NOW IS DISABLED WITH ITS REASON STATED** (the umbrella's rule 4): `disabled`, and the
 * reason as its `aria-description` and its tooltip. The keys skip it.
 */
export function radioGroup(
  g: DisplayGroup,
  choiceClass: string,
): { readonly el: HTMLElement; readonly sync: () => void } {
  const el = document.createElement('div')
  el.setAttribute('role', 'radiogroup')
  el.setAttribute('aria-label', g.label)
  if (g.description !== undefined) el.setAttribute('aria-description', g.description)
  const radios = g.choices.map((c) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.className = choiceClass
    b.setAttribute('role', 'radio')
    b.dataset.value = c.value
    b.textContent = c.label
    return b
  })
  const sync = (): void => {
    const now = g.current()
    const whole = g.disabled?.() ?? null
    for (const [i, b] of radios.entries()) {
      const on = b.dataset.value === now
      b.setAttribute('aria-checked', String(on))
      b.tabIndex = on ? 0 : -1
      const reason = whole ?? g.choices[i]?.disabled?.() ?? null
      b.disabled = reason !== null
      const said = reason ?? g.choices[i]?.hint?.() ?? null
      if (said === null) {
        b.removeAttribute('aria-description')
        b.removeAttribute('title')
      } else {
        b.setAttribute('aria-description', said)
        b.title = said
      }
    }
  }
  const choose = (b: HTMLButtonElement): void => {
    g.pick(b.dataset.value ?? '')
    sync()
  }
  for (const [i, b] of radios.entries()) {
    b.addEventListener('click', () => choose(b))
    b.addEventListener('keydown', (e) => {
      if (e.altKey || e.ctrlKey || e.metaKey) return
      const by =
        e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
      if (by === 0) return
      let next: HTMLButtonElement | undefined
      for (let k = 1; k < radios.length && next === undefined; k += 1) {
        const candidate = radios[(i + by * k + radios.length * k) % radios.length]
        if (candidate !== undefined && !candidate.disabled) next = candidate
      }
      if (next === undefined) return
      e.preventDefault()
      next.focus()
      choose(next)
    })
  }
  el.append(...radios)
  sync()
  return { el, sync }
}

/** `g` as its `group` of toggle buttons, `radioGroup`'s twin. A press leaves the focus on its button. */
function toggleGroup(g: ToggleGroup): {
  readonly el: HTMLElement
  readonly buttons: readonly HTMLButtonElement[]
  readonly sync: () => void
} {
  const el = document.createElement('div')
  el.setAttribute('role', 'group')
  el.setAttribute('aria-label', g.label)
  const buttons = g.choices.map((c) => {
    const b = document.createElement('button')
    b.type = 'button'
    b.className = 'view-menu-choice'
    b.dataset.value = c.value
    b.textContent = c.label
    if (c.hint !== '') b.title = c.hint
    if (c.intent !== undefined) watchIntent(b, c.intent)
    return b
  })
  const sync = (): void => {
    const [now, fallback] = [g.set(), g.fallback()]
    for (const b of buttons) {
      b.setAttribute('aria-pressed', String(b.dataset.value === now))
      const isDefault = b.dataset.value === fallback
      b.classList.toggle('is-default', isDefault)
      const said = [isDefault ? 'the default' : '', b.title].filter((part) => part !== '').join(', ')
      if (said === '') b.removeAttribute('aria-description')
      else b.setAttribute('aria-description', said)
    }
  }
  for (const b of buttons) {
    b.addEventListener('click', () => {
      const value = b.dataset.value ?? ''
      g.press(value === g.set() ? null : value)
      sync()
    })
  }
  el.append(...buttons)
  sync()
  return { el, buttons, sync }
}

/**
 * A split with the two things its list is built from, or no split: a split without either would build no list at all,
 * so the type asks for them together.
 */
type SplitOptions =
  | { readonly split?: undefined; readonly kind?: ViewKind; readonly choices?: () => SplitChoices }
  | {
      readonly split: (dir: Dir, choice: PaneChoice) => void
      /** The view's own kind, which a split's list offers first, as another view of this. */
      readonly kind: ViewKind
      readonly choices: () => SplitChoices
    }

export type ViewMenuOptions = SplitOptions & {
  readonly close?: () => void
  /**
   * Reformat this view's document.
   *
   * **IT NEVER REPORTS A FAILURE, BECAUSE THERE IS NOT ONE TO REPORT.** `Language::format` answers
   * `None` for text that does not parse and the client turns that into no edits, so formatting a
   * half-typed buffer does nothing visible. That is what makes *format on blur* safe to leave on.
   */
  readonly format?: () => void
  /** Whether the document's language has a formatter, read each time the menu is brought up to date; absent, it has. */
  readonly formats?: () => boolean
  /** A λ view's display settings — present only on a λ view. */
  readonly display?: DisplayMenu
  /** Moving this view a step in its layout — the view layouts spec §9. */
  readonly move?: ViewMove
}

/**
 * A view's four move items: what a press does, and why a direction cannot be taken now, or `null` when it can.
 *
 * **`refusal` IS A THUNK, ASKED WHEN THE MENU OPENS**, as `choices` is: whether a move applies is a fact about the
 * whole tree, which any other view's gesture changes, and the menu is opened at most once a gesture.
 */
export type ViewMove = {
  readonly go: (direction: MoveDirection) => void
  readonly refusal: (direction: MoveDirection) => string | null
}

let viewMenuSeq = 0

/** One menu item: an optional icon and its label. */
function item(className: string, label: string, glyph?: IconName): HTMLButtonElement {
  const b = document.createElement('button')
  b.type = 'button'
  b.className = className
  if (glyph !== undefined) b.append(icon(glyph))
  const l = document.createElement('span')
  l.className = 'view-menu-label'
  l.textContent = label
  b.append(l)
  return b
}

/**
 * `check` as a menu item, a `checkbox` (`DisplayMenu`'s doc has why not a `menuitemcheckbox`), and what puts its
 * check in step with `check.on()`. **A SETTING, NOT AN ACTION**: it leaves the menu open as a display choice does, its
 * check saying it is in force.
 */
function checkItem(
  className: string,
  label: string,
  check: DisplayCheck,
): { readonly el: HTMLButtonElement; readonly sync: () => void } {
  const el = item(className, label)
  // Reserve weight-600 width on the label without doubling the button's accessible name.
  const text = el.querySelector<HTMLElement>('.view-menu-label')
  if (text !== null) text.dataset.reserve = label
  el.setAttribute('aria-label', label)
  el.setAttribute('role', 'checkbox')
  if (check.hint !== undefined) {
    el.title = check.hint
    el.setAttribute('aria-description', check.hint)
  }
  const sync = (): void => el.setAttribute('aria-checked', String(check.on()))
  sync()
  el.addEventListener('click', () => {
    check.set(!check.on())
    sync()
  })
  return { el, sync }
}

/**
 * A view's `⋯` menu and its `✕` — Plan 7 part 2 spec §7.
 *
 * **ONE GLYPH, ONE MEANING (umbrella §4 rule 2).** `⋯` only ever opens a view's menu and `✕` only ever closes a
 * view. The two splits are menu items rather than controls in a view's strip, because neither is a thing a user
 * does every few seconds.
 *
 * **THE ITEMS STAY IN THE DOM WHILE THE MENU IS CLOSED, ADDED AND REMOVED AS THEY APPLY**, this file's idiom for a
 * control that cannot apply (removed, not disabled — rule 4), but for a move in tiles, disabled with its reason (§9.3
 * of the view layouts spec). The popover hides them, nothing is built per frame, and an empty menu's `⋯` is removed.
 *
 * **A SPLIT IS TWO CHOICES IN ONE MENU.** Choosing *split right* or *split down* replaces the main items with
 * the kinds a new view could show, the view's own first and reading *another view of this*, then the
 * others, then *source* while the tree has none. The list is built at that moment from `choices()`,
 * which is a thunk because the list is read when it is needed and never per frame.
 * Closing the menu puts the main items back.
 *
 * **EVERY ITEM CLOSES THE MENU BEFORE IT RUNS**, so no item is left on screen describing a view the action
 * just changed, and focus goes back to what held it before the menu opened — the popover's own behaviour on a
 * light dismiss or a `hidePopover` while focus is inside it. **A SPLIT'S CHOICE IS WHERE THAT FAILS:** the focus
 * leaves with the list and nothing hands it back, so it falls to `<body>` unless the split puts it
 * somewhere — which `pane-host.ts`'s `split` does, in the view it made or, refused, in its own.
 * **A DISPLAY SETTING'S CHOICES ARE THE EXCEPTION:** a choice leaves the menu open
 * and the focus on it, because a setting is picked and then looked at, and the group itself says which
 * choice is now in force — the arrows would have nothing to move between in a menu that closed on each.
 * "expand all" is a setting too, and leaves it open; "reset folds" is an action, and closes it like the rest.
 */
export function viewMenu(actions: HTMLElement, opts: ViewMenuOptions): ViewMenu {
  const n = viewMenuSeq++
  const menu = document.createElement('div')
  menu.className = 'view-menu'
  menu.id = `view-menu-${n}`
  menu.popover = 'auto'
  const main = document.createElement('div')
  main.className = 'view-menu-main'
  const splitList = document.createElement('div')
  splitList.className = 'view-menu-kinds'
  menu.append(main, splitList)

  const more = document.createElement('button')
  more.type = 'button'
  more.className = 'view-more'
  more.append(icon('more'))
  more.title = 'view actions'
  more.setAttribute('aria-label', 'view actions')
  // A DISCLOSURE, as the title is: the popover is not a `menu` (`DisplayMenu`'s doc).
  more.setAttribute('aria-controls', menu.id)
  more.setAttribute('aria-expanded', 'false')
  more.popoverTargetElement = menu

  const close = document.createElement('button')
  close.type = 'button'
  close.className = 'view-close'
  close.append(icon('close'))
  close.title = 'close this view'
  close.setAttribute('aria-label', 'close this view')
  if (opts.close !== undefined) {
    const onClose = opts.close
    close.addEventListener('click', onClose)
  }

  const shut = (): void => {
    if (menu.matches(':popover-open')) menu.hidePopover()
  }

  const splitItems: HTMLButtonElement[] = []
  if (opts.split !== undefined) {
    const split = opts.split
    const choices = opts.choices
    const current = opts.kind
    for (const [dir, label] of [
      ['row', 'split right'],
      ['column', 'split down'],
    ] as const) {
      const b = item('view-split', label)
      b.dataset.dir = dir
      b.addEventListener('click', () => {
        const { sourceAvailable } = choices()
        const built: HTMLButtonElement[] = []
        const add = (text: string, choice: PaneChoice, mark: (el: HTMLButtonElement) => void) => {
          const p = document.createElement('button')
          p.type = 'button'
          p.textContent = text
          mark(p)
          p.addEventListener('click', () => {
            shut()
            split(dir, choice)
          })
          built.push(p)
        }
        for (const k of splitKinds(current)) {
          const same = k === current
          add(same ? 'another view of this' : LEG_NAME[k], { kind: k }, (p) => {
            if (same) p.dataset.same = ''
            p.dataset.binding = k
          })
        }
        if (sourceAvailable)
          add('source', { kind: 'source' }, (p) => {
            p.dataset.source = ''
          })
        main.hidden = true
        splitList.replaceChildren(...built)
        built[0]?.focus()
      })
      splitItems.push(b)
    }
  }

  // **A MOVE THAT CANNOT BE TAKEN NOW IS DISABLED WITH ITS REASON, NOT REMOVED** (the view layouts spec §9.3), unlike
  // a split on the Stage: which of the four apply changes with every gesture on any view, and items that came and went
  // would move the rest of the menu under the pointer. The reason is the item's `aria-description` and tooltip, as a
  // display choice's is (`radioGroup`).
  const moveItems: HTMLButtonElement[] = []
  const syncMoves = (): void => {
    if (opts.move === undefined) return
    for (const [i, d] of MOVE_DIRECTIONS.entries()) {
      const b = moveItems[i]
      if (b === undefined) continue
      const reason = opts.move.refusal(d)
      b.disabled = reason !== null
      if (reason === null) {
        b.removeAttribute('aria-description')
        b.removeAttribute('title')
      } else {
        b.setAttribute('aria-description', reason)
        b.title = reason
      }
    }
  }
  if (opts.move !== undefined) {
    const go = opts.move.go
    for (const d of MOVE_DIRECTIONS) {
      const b = item('view-move', `move view ${d}`)
      b.dataset.direction = d
      b.addEventListener('click', () => {
        shut()
        go(d)
      })
      moveItems.push(b)
    }
  }

  const fmt = opts.format === undefined ? null : item('format-doc', 'format', 'format')
  if (fmt !== null && opts.format !== undefined) {
    const run = opts.format
    fmt.addEventListener('click', () => {
      shut()
      run()
    })
  }

  const line = (): HTMLElement => {
    const hr = document.createElement('hr')
    hr.className = 'view-menu-sep'
    return hr
  }
  const sep = line()

  /** The items under the layout's, each with the line over it where it has one (`DisplayCheck.apart`). */
  const displayItems: { readonly el: HTMLElement; readonly visible?: () => boolean; readonly over?: HTMLElement }[] = []
  const syncs: (() => void)[] = []
  const syncChecked = (): void => {
    for (const s of syncs) s()
  }
  const addItem = (
    added: { readonly el: HTMLElement; readonly sync: () => void },
    visible?: () => boolean,
    over?: HTMLElement,
  ): { readonly sync: () => void } => {
    syncs.push(added.sync)
    displayItems.push({
      el: added.el,
      ...(visible === undefined ? {} : { visible }),
      ...(over === undefined ? {} : { over }),
    })
    return added
  }
  const addCheckItem = (
    className: string,
    label: string,
    check: DisplayCheck,
    visible?: () => boolean,
  ): { readonly sync: () => void } =>
    addItem(checkItem(className, label, check), visible, check.apart === true ? line() : undefined)
  /** Put `group`'s name above its choices, and reserve the room each takes in bold. */
  const dressGroup = (group: HTMLElement, label: string): void => {
    group.className = 'view-menu-group'
    for (const b of group.querySelectorAll<HTMLButtonElement>('.view-menu-choice')) {
      const name = b.textContent ?? ''
      b.dataset.reserve = name
      b.setAttribute('aria-label', name)
    }
    const title = document.createElement('span')
    title.className = 'view-menu-group-label'
    title.setAttribute('aria-hidden', 'true')
    title.textContent = label
    group.prepend(title)
  }
  const addGroupItem = (g: DisplayGroup, visible?: () => boolean): { readonly sync: () => void } => {
    const group = radioGroup(g, 'view-menu-choice')
    dressGroup(group.el, g.label)
    return addItem(group, visible)
  }
  if (opts.display !== undefined) {
    const display = opts.display
    for (const g of display.groups) addGroupItem(g)
    addCheckItem('expand-all', 'expand all', display.expandAll)
    const reset = item('reset-folds', 'reset folds')
    reset.addEventListener('click', () => {
      shut()
      display.reset()
    })
    displayItems.push({ el: reset })
  }

  /**
   * Keep a menu too tall for the room it has at the height it opened with. **CHROMIUM TRIES THE UNCAPPED PLACEMENTS
   * AGAIN AT A LATER LAYOUT**, and nothing scrolls in those: a menu scrolled down would jump to its top as the press of
   * a choice moves the focus, and the release would miss the choice.
   */
  const holdHeight = (): void => {
    const at = menu.scrollTop
    menu.classList.remove('is-capped')
    menu.style.maxHeight = ''
    if (menu.scrollHeight <= menu.clientHeight) return
    // ROUNDED DOWN, or a fraction of a pixel too much would have it fit nowhere.
    menu.style.maxHeight = `${Math.floor(Number.parseFloat(getComputedStyle(menu).height))}px`
    menu.classList.add('is-capped')
    menu.scrollTop = at
  }
  menu.addEventListener('toggle', (e) => {
    if (e.newState === 'open') {
      holdHeight()
      window.addEventListener('resize', holdHeight)
    } else window.removeEventListener('resize', holdHeight)
  })
  menu.addEventListener('beforetoggle', (e) => {
    const open = e.newState === 'open'
    more.setAttribute('aria-expanded', String(open))
    if (open) {
      menu.classList.remove('is-capped')
      menu.style.maxHeight = ''
      sync()
      syncChecked()
      // BEFORE THE FIRST ITEM IS CHOSEN BELOW, which skips a disabled one.
      syncMoves()
      // THE FIRST ITEM A TAB COULD REACH, which in a radio group is its checked choice and not its first.
      // The last open's mark is cleared first: an unchecked choice is still focusable, and the popover
      // focuses the first `autofocus` in tree order, so a stale one before the checked choice would win.
      for (const b of main.querySelectorAll<HTMLButtonElement>('button[autofocus]')) b.autofocus = false
      const first = main.querySelector<HTMLButtonElement>('button:not([disabled]):not([tabindex="-1"])')
      if (first !== null) first.autofocus = true
      return
    }
    splitList.replaceChildren()
    main.hidden = false
  })

  let canClose = false
  let tiled = false

  const sync = (): void => {
    const layout: HTMLElement[] = tiled ? [...splitItems, ...moveItems] : []
    const other: HTMLElement[] = []
    if (fmt !== null && (opts.formats?.() ?? true)) other.push(fmt)
    for (const d of displayItems) {
      if (d.visible !== undefined && !d.visible()) continue
      // NO LINE WITH NOTHING OVER IT but the menu's edge or `sep`, which would be drawn beside it.
      if (d.over !== undefined && other.length > 0) other.push(d.over)
      other.push(d.el)
    }
    const wanted: HTMLElement[] =
      layout.length > 0 && other.length > 0 ? [...layout, sep, ...other] : [...layout, ...other]
    // RECONCILED, NOT REPLACED, FOR `paint`'s REASON ONE LEVEL OUT: `replaceChildren` takes every item
    // out of the document, and an item holding the focus does not get it back. Reachable while the menu
    // is open and a frame changes what applies — a recording ending.
    const same = wanted.length === main.children.length && wanted.every((b, i) => main.children[i] === b)
    if (!same) {
      const going = [...main.children].filter((child) => !wanted.includes(child as HTMLElement))
      // A CONTROL REMOVED BY A STATE CHANGE MUST NOT TAKE THE FOCUS WITH IT — spec §11's fourth rule, at
      // the instance the spec names by hand: the split items when Stage is chosen. It is reachable with
      // the menu OPEN, which is the only way a user can be standing on one of these when the state
      // changes. `main` is "the same menu"; the candidates are filtered against `going` (including
      // descendants of departing groups) because `nearest` walks the menu as it stands BEFORE the
      // removal, so a departing sibling or choice inside a departing group would otherwise be handed the
      // focus a moment before it leaves too.
      if (going.length > 0) {
        const candidates = nearest(main, going[0] as Element).filter((el) => !going.some((g) => g.contains(el)))
        handOff(going, candidates)
      }
      for (const child of going) child.remove()
      for (const [i, b] of wanted.entries()) {
        const at = main.children[i]
        if (at === b) continue
        if (at === undefined) main.append(b)
        else main.insertBefore(b, at)
      }
      if (menu.matches(':popover-open')) holdHeight()
    }
    const showMore = wanted.length > 0
    // `⋯` GOES AFTER THE VIEW'S OWN ACTIONS AND BEFORE `✕`, the umbrella's order: before `✕` when it is there,
    // at the end when it is not. Prepended, it would pass whatever the view had mounted there (`follow redex`).
    if (showMore && more.parentNode === null) {
      if (close.parentNode === actions) close.before(more, menu)
      else actions.append(more, menu)
    }
    if (!showMore && more.parentNode !== null) {
      shut()
      more.remove()
      menu.remove()
    }
    if (canClose && close.parentNode === null && opts.close !== undefined) actions.append(close)
    if (!canClose && close.parentNode !== null) close.remove()
  }
  // `format` AND THE DISPLAY SETTINGS APPLY FROM THE START, AND NO SETTER WOULD EVER MOUNT THEM: each setter syncs
  // only on a change, so a view whose other state never left its first value would have no `⋯`. Mounted here, `⋯` is
  // in `actions` before the view appends anything of its own, so a view with settings prepends its actions.
  if (fmt !== null || displayItems.length > 0) sync()

  /** An item added after the menu was built: mounted now, and again at each `sync`, which can show or hide it. */
  const mounted = (added: { readonly sync: () => void }): { readonly sync: () => void } => {
    sync()
    return {
      sync() {
        added.sync()
        sync()
      },
    }
  }

  return {
    sync,
    onOpen(run: () => void): void {
      menu.addEventListener('toggle', (e) => {
        if (e.newState === 'open') run()
      })
    },
    setLayout(nextClose: boolean, nextTiled: boolean): void {
      if (nextClose === canClose && nextTiled === tiled) return
      canClose = nextClose
      tiled = nextTiled
      sync()
    },
    addCheck: (className, label, check, visible) => mounted(addCheckItem(className, label, check, visible)),
    addGroup: (g, visible) => mounted(addGroupItem(g, visible)),
    addToggles: (g) => {
      const group = toggleGroup(g)
      dressGroup(group.el, g.label)
      for (const b of group.buttons) {
        const mark = document.createElement('span')
        mark.className = 'view-menu-default'
        mark.setAttribute('aria-hidden', 'true')
        mark.textContent = 'default'
        b.append(mark)
      }
      return mounted(addItem(group))
    },
    addControl: (el, syncControl, visible) => mounted(addItem({ el, sync: syncControl }, visible)),
  }
}
