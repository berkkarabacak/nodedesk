import { useEffect, useLayoutEffect, useRef } from 'react'
import { keysOf, type Jump } from '../lib/jumps'

/** Somebody chooses keys at the moment, so they lead nowhere. */
export const CHOOSING = '[data-choosing]'

/** Hears the keys for going to another PC before the page does. `go` says false if they lead nowhere now. */
export function useJumps(all: Jump[], go: (to: string, again: boolean) => boolean) {
  const now = useRef({ all, go })
  useLayoutEffect(() => { now.current = { all, go } })
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const keys = keysOf(event)
      const jump = keys && now.current.all.find(one => one.keys === keys)
      if (!jump || document.querySelector(`dialog[open], ${CHOOSING}`) || !now.current.go(jump.to, event.repeat)) return
      event.preventDefault()
      event.stopPropagation()
    }
    window.addEventListener('keydown', press, true)
    return () => window.removeEventListener('keydown', press, true)
  }, [])
}
