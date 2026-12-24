import { getCurrentWindow } from '@tauri-apps/api/window'
import { useEffect, useState } from 'react'

async function look(): Promise<boolean> {
  const here = getCurrentWindow()
  // The page of a locked PC is hidden too.
  return !document.hidden && (await here.isVisible()) && !(await here.isMinimized())
}

/** Whether a person can see this window at the moment. */
export function useShowing(): boolean {
  const [showing, setShowing] = useState(false)
  useEffect(() => {
    let here = true
    const check = () => void look().then(now => here && setShowing(now), () => {})
    check()
    // Minimising a window is not always announced to its page.
    const timer = setInterval(check, 1000)
    for (const name of ['focus', 'blur']) window.addEventListener(name, check)
    document.addEventListener('visibilitychange', check)
    return () => {
      here = false
      clearInterval(timer)
      for (const name of ['focus', 'blur']) window.removeEventListener(name, check)
      document.removeEventListener('visibilitychange', check)
    }
  }, [])
  return showing
}
