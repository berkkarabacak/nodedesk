import { useCallback, useEffect, useRef, useState, type MouseEvent, type RefObject } from 'react'

export type FullScreen = {
  full: boolean
  /** Even the Windows key belongs to the page at the moment. */
  whole: () => boolean
  /** A finger began it. */
  finger: boolean
  toggle: (event: MouseEvent) => void
}

/**
 * Full screen for one part of the page. `some`: there is something to show in it, otherwise it ends. `keys`: the Windows
 * key and Alt+Tab belong to it then.
 */
export function useFullScreen(part: RefObject<HTMLElement | null>, some: boolean, keys: boolean): FullScreen {
  const [full, setFull] = useState(!!document.fullscreenElement)
  const [finger, setFinger] = useState(false)
  const locked = useRef(false)

  useEffect(() => {
    const changed = () => setFull(!!document.fullscreenElement)
    document.addEventListener('fullscreenchange', changed)
    return () => {
      document.removeEventListener('fullscreenchange', changed)
      if (document.fullscreenElement) void document.exitFullscreen()
    }
  }, [])

  useEffect(() => {
    if (!some && document.fullscreenElement) void document.exitFullscreen()
  }, [some])

  useEffect(() => {
    if (!full || !keys) return
    let here = true
    void navigator.keyboard?.lock().then(() => { locked.current = here }, () => {})
    return () => {
      here = false
      locked.current = false
      navigator.keyboard?.unlock()
    }
  }, [full, keys])

  const toggle = useCallback((event: MouseEvent) => {
    setFinger((event.nativeEvent as PointerEvent).pointerType === 'touch')
    void (document.fullscreenElement ? document.exitFullscreen() : part.current?.requestFullscreen())?.catch(() => {})
  }, [part])
  const whole = useCallback(() => locked.current, [])
  return { full, finger, whole, toggle }
}
