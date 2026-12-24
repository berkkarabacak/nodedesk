import { useCallback, useEffect, useRef, useState, type MouseEvent, type RefObject } from 'react'

export type FullScreen = {
  full: boolean
  /** Even the Windows key belongs to the page at the moment. */
  whole: () => boolean
  /** A finger began it. */
  finger: boolean
  toggle: (event: MouseEvent) => void
}

/** Full screen for one part of the page. */
export function useFullScreen(part: RefObject<HTMLElement | null>): FullScreen {
  const [full, setFull] = useState(!!document.fullscreenElement)
  const [finger, setFinger] = useState(false)
  const locked = useRef(false)

  useEffect(() => {
    const changed = () => {
      setFull(!!document.fullscreenElement)
      locked.current = false
      if (!document.fullscreenElement) navigator.keyboard?.unlock()
      else void navigator.keyboard?.lock().then(() => { locked.current = !!document.fullscreenElement }, () => {})
    }
    document.addEventListener('fullscreenchange', changed)
    return () => {
      document.removeEventListener('fullscreenchange', changed)
      if (document.fullscreenElement) void document.exitFullscreen()
    }
  }, [])

  const toggle = useCallback((event: MouseEvent) => {
    setFinger((event.nativeEvent as PointerEvent).pointerType === 'touch')
    void (document.fullscreenElement ? document.exitFullscreen() : part.current?.requestFullscreen())?.catch(() => {})
  }, [part])
  const whole = useCallback(() => locked.current, [])
  return { full, finger, whole, toggle }
}
