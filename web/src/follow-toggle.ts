export type FollowToggleState = {
  readonly following: boolean
  readonly disabledReason: string | null
}

export type FollowToggle = {
  readonly el: HTMLButtonElement
  sync(state: FollowToggleState): void
}

/**
 * Pressed/unpressed `follow` toggle button shared across view and panel headers.
 * Syncs `aria-pressed`, `disabled`, and tooltip (`title`) from the owner's follow state.
 */
export function createFollowToggle(o: {
  readonly className: string
  readonly description: string
  readonly onToggle: () => void
}): FollowToggle {
  const el = document.createElement('button')
  el.type = 'button'
  el.className = o.className ? `follow-toggle ${o.className}` : 'follow-toggle'
  el.setAttribute('aria-pressed', 'false')
  el.textContent = 'follow'
  el.title = o.description
  el.addEventListener('click', () => o.onToggle())

  return {
    el,
    sync({ following, disabledReason }) {
      if (disabledReason !== null) {
        el.disabled = true
        el.setAttribute('aria-pressed', 'false')
        el.title = disabledReason
      } else {
        el.disabled = false
        el.setAttribute('aria-pressed', String(following))
        el.title = o.description
      }
    },
  }
}
