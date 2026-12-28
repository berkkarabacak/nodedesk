import { useLayoutEffect, useRef, type FocusEvent } from 'react'

/**
 * Some buttons go away when they are pressed. Whoever pressed one with the keyboard then goes on at the title of the page,
 * and not in front of everything. The result goes to what holds these buttons, in the component that takes them away.
 */
export function useFocusKept() {
  const last = useRef<Element | null>(null)
  useLayoutEffect(() => {
    if (!last.current || last.current.isConnected) return
    last.current = null
    if (document.activeElement === document.body) document.querySelector('h1')?.focus({ preventScroll: true })
  })
  return {
    onFocus: (event: FocusEvent) => { last.current = event.target },
    // Without a next one, the button itself is gone or somebody looks at another window for a moment.
    onBlur: (event: FocusEvent) => { if (event.relatedTarget) last.current = null },
  }
}
