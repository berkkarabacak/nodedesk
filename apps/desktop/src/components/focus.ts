import { useLayoutEffect, useRef, type FocusEvent } from 'react'
import { flushSync } from 'react-dom'

/**
 * Some buttons go away when they are pressed. Whoever pressed one with the keyboard then goes on at the title of the page,
 * or at what is marked with `data-rest` where there is none, and not in front of everything. On a long page `next` names
 * something nearer. The result goes to what holds these buttons, in the component that takes them away.
 */
export function useFocusKept(next = 'h1[tabindex], [data-rest]') {
  const last = useRef<Element | null>(null)
  useLayoutEffect(() => {
    if (!last.current || last.current.isConnected) return
    last.current = null
    if (document.activeElement !== document.body) return
    // Another PC that is open behind this one has the same.
    const there = [...document.querySelectorAll<HTMLElement>(next)].find(one => !one.closest('[inert]'))
    there?.focus({ preventScroll: true })
  })
  return {
    onFocus: (event: FocusEvent) => { last.current = event.target },
    // Without a next one, the button itself is gone or somebody looks at another window for a moment.
    onBlur: (event: FocusEvent) => { if (event.relatedTarget) last.current = null },
  }
}

let walking = false

/** Goes to another tab with the keys. The list that had the focus may be gone afterwards, so this remembers it. */
export function walk(step: () => void) {
  walking = true
  try {
    flushSync(step)
  } finally {
    walking = false
  }
}

/** Somebody goes through the tabs with the keys, and must not lose the focus to the page that comes to the front. */
export const inTabs = () => walking || !!document.activeElement?.closest('[role=tablist]')

/** The tab in front, in the list inside this, or the first button of a window without tabs. */
export const chosenTab = (inside: HTMLElement | null) => inside?.querySelector<HTMLElement>('[role=tab][aria-selected=true], [data-first]')
