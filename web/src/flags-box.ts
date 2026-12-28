import { focusHolder } from './focus-handoff'
import { type FlagKind, parseLine, refusal, takes } from './view-flags'

/** The flags line of the view a box sits in. */
export type FlagsPort = {
  readonly kind: FlagKind
  /** The line in force. */
  current(): string
  /** Takes a line the view accepts, single-spaced, that is not the one in force. */
  apply(line: string): void
}

export type FlagsBox = {
  readonly el: HTMLElement
  sync(): void
  /** Give `why` in the box's message, for a choice made elsewhere that the view refuses. What the box holds stays. */
  say(why: string): void
}

/** Unique ids for the messages: `aria-describedby` names one, and every view with flags has its own. */
let messageSeq = 0

/**
 * A view's compile flags box. An entry applies on Enter or when the focus leaves, and Escape puts the line in force
 * back. An entry the view refuses stays in the box, marked, with why in a message under it, which goes at the next
 * press elsewhere or Escape and is back whenever the box gets the focus. Nothing on the page moves for it: the message
 * is a popover.
 *
 * `sync`, for the view to call on every render, brings the box to the line in force. It leaves an entry being typed
 * alone, and a refused one until another line comes into force: a shortcut's pick, say, which starts from the line in
 * force and not from what the box shows.
 */
export function flagsBox(on: FlagsPort): FlagsBox {
  const el = document.createElement('span')
  el.className = 'flags-box'
  const input = document.createElement('input')
  input.type = 'text'
  input.placeholder = 'flags'
  input.spellcheck = false
  input.autocomplete = 'off'
  input.setAttribute('autocapitalize', 'off')
  input.setAttribute('aria-label', 'compile flags')
  const message = document.createElement('div')
  message.className = 'flags-message'
  message.id = `flags-message-${messageSeq++}`
  // MANUAL: an `auto` one would take the page's next Escape and close any menu that is open.
  message.popover = 'manual'
  message.setAttribute('role', 'alert')
  el.append(input, message)

  const hint = takes(on.kind)
  // ITS OWN, or the tooltip would be its description, whose first line is the value read just before it. A refusal's
  // `aria-describedby` goes before it.
  input.setAttribute('aria-description', hint)
  /** The line in force, which the box can be too narrow to show, and what the view takes. */
  const tooltip = (): string => (on.current() === '' ? hint : `${on.current()}\n\n${hint}`)
  /** The box holds an entry that is not applied. */
  let entered = false
  /** The focus has left the box, and what becomes of the entry is not settled yet. */
  let leaving = false
  /** The line in force when the entry was refused, or `null` while it is not refused. */
  let refusedOver: string | null = null
  /** Why it was refused. */
  let refusedFor = ''

  const isOpen = (): boolean => message.matches(':popover-open')
  const elsewhere = (e: PointerEvent): void => {
    if (!e.composedPath().includes(el)) hide()
  }
  const escaped = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') hide()
  }
  const hide = (): void => {
    if (isOpen()) message.hidePopover()
    else closed()
  }
  const closed = (): void => {
    document.removeEventListener('pointerdown', elsewhere, true)
    window.removeEventListener('keydown', escaped, true)
    input.title = tooltip()
  }
  // THE PAGE CLOSES EVERY OPEN POPOVER ITSELF, before it changes its layout.
  message.addEventListener('beforetoggle', (e) => {
    if (e.newState === 'closed') closed()
  })
  const show = (why: string): void => {
    message.textContent = why
    // ITS ANCHOR IS THE BOX, by `source`, as a menu's is the button that opens it.
    if (!isOpen()) message.showPopover({ source: input })
    document.addEventListener('pointerdown', elsewhere, true)
    // ON THE WINDOW, as the press comes in: an armed view key stops its Escape there.
    window.addEventListener('keydown', escaped, true)
    // The tooltip would be drawn over the message.
    input.title = ''
  }

  const clearRefusal = (): void => {
    refusedOver = null
    input.removeAttribute('aria-invalid')
    input.removeAttribute('aria-describedby')
    hide()
  }
  const refuse = (why: string): void => {
    refusedOver = on.current()
    refusedFor = why
    input.setAttribute('aria-invalid', 'true')
    input.setAttribute('aria-describedby', message.id)
    show(why)
  }
  /** Put the line in force in the box, in place of any entry. */
  const put = (): void => {
    entered = false
    clearRefusal()
    if (input.value !== on.current()) input.value = on.current()
  }
  const apply = (): void => {
    if (!entered) return
    // SPLIT WHERE THE PARSER SPLITS: `\s` is another set of characters.
    const line = input.value
      .split(/\p{White_Space}+/u)
      .filter((token) => token !== '')
      .join(' ')
    const parsed = parseLine(on.kind, line)
    if (!parsed.ok) {
      refuse(refusal(on.kind, parsed))
      return
    }
    // NOT AN ENTRY ANY MORE, so that a render `apply` starts brings the box to the new line.
    entered = false
    if (line !== on.current()) on.apply(line)
    put()
  }

  input.addEventListener('input', () => {
    entered = input.value !== on.current()
    clearRefusal()
  })
  input.addEventListener('keydown', (e) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return
    if (e.key === 'Enter') apply()
    else if (e.key === 'Escape' && entered) {
      // USED, so the link's clear leaves this press alone. With nothing to put back it goes on to the page.
      e.preventDefault()
      put()
    }
  })
  input.addEventListener('focus', () => {
    if (refusedOver !== null) show(refusedFor)
  })
  input.addEventListener('focusout', () => {
    // NOT AT ONCE: Chromium sends this while the view is being taken off the page, where a line must not be applied
    // midway through the layout's change, and where it is not known yet whether the focus comes back. After a rebuild
    // that gives it back, and while only the window has lost it (`focusHolder`), the entry is still being typed. A view
    // that is put away drops one not refused, or it would read as the line in force once the view is back.
    leaving = true
    queueMicrotask(() => {
      leaving = false
      if (refusedOver !== null || focusHolder() === input) return
      if (input.isConnected) apply()
      else put()
    })
  })
  put()
  return {
    el,
    sync() {
      const line = on.current()
      // ASKED AND NOT REMEMBERED: Firefox sends no `focusout` for a focused box taken off the page.
      const typing = entered && (leaving || focusHolder() === input)
      if (refusedOver !== null ? refusedOver !== line : !typing && input.value !== line) put()
      // THE LINE CAN CHANGE UNDER AN ENTRY that stays in the box.
      if (!isOpen() && input.title !== tooltip()) input.title = tooltip()
    },
    say: show,
  }
}
