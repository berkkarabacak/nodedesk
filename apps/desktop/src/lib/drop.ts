import { getCurrentWebview } from '@tauri-apps/api/webview'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { Device } from './remote'
import { grey, NONE, nobody } from './words'

/** The device whose card is at this place. Windows counts real points of the screen, and the page its own. */
export function whose({ x, y }: { x: number; y: number }): string | null {
  const there = document.elementFromPoint?.(x / devicePixelRatio, y / devicePixelRatio)
  return there?.closest<HTMLElement>('[data-device]')?.dataset.device ?? null
}

/** Files go to this device, or somebody has to choose one, or they go nowhere and `no` says why. */
export type Goal = { to: Device } | { ask: true } | { no: string }

/**
 * Where files go. `at` is the id of a device, or null for beside them all: then one PC that can take files is enough.
 * `why` says why files cannot go to a device, and null if they can.
 */
export function goal(devices: Device[], at: string | null, why: (device: Device) => string | null): Goal {
  const chosen = devices.find(({ id }) => id === at)
  if (chosen) {
    const no = why(chosen)
    return no ? { no } : { to: chosen }
  }
  if (!devices.length) return { no: `${nobody[0]}.` }
  const pcs = devices.filter(({ platform }) => platform === 'windows')
  const able = pcs.filter(pc => !why(pc))
  if (able.length) return able.length > 1 ? { ask: true } : { to: able[0] }
  return { no: pcs.length > 1 ? NONE : pcs.length ? why(pcs[0]) ?? NONE : grey(devices[0]) ?? NONE }
}

/**
 * Files that somebody holds over the window, and the device below them. Null while there are none.
 * `welcome` is asked when they come. If it says no, nothing happens with them.
 */
export function useHeld(welcome: () => boolean, onDrop: (paths: string[], at: string | null) => void): { at: string | null } | null {
  const [held, setHeld] = useState<{ at: string | null } | null>(null)
  const now = useRef({ welcome, onDrop })
  useLayoutEffect(() => { now.current = { welcome, onDrop } })
  useEffect(() => {
    let here = true
    let files = false
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (!here) return
      // Text and pictures from a web page have no paths.
      if (payload.type === 'enter') files = payload.paths.length > 0 && now.current.welcome()
      if (payload.type === 'leave') files = false
      if (!files || payload.type === 'leave') return setHeld(null)
      const at = whose(payload.position)
      if (payload.type !== 'drop') return setHeld(before => (before?.at === at ? before : { at }))
      files = false
      setHeld(null)
      now.current.onDrop(payload.paths, at)
    })
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return held
}
