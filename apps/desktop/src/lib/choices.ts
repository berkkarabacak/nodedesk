import { useEffect, useState } from 'react'
import { choices, type Choices } from './remote'

export type View = Choices['pcs'][string]

/** How somebody wants to see and hear this PC. The picture is the same for all of them, as the settings say. */
export function viewOf(kept: Choices | null | undefined, id: string): View {
  const { quality = 'auto', sound = true, pcs } = kept ?? {}
  return { sound, ...pcs?.[id], quality }
}

/** Undefined until the native half has answered, and null if it cannot keep anything. */
export function useChoices(): Choices | null | undefined {
  const [kept, setKept] = useState<Choices | null>()
  useEffect(() => {
    let here = true
    let newer = false
    const listening = choices.onChange(next => {
      newer = true
      if (here) setKept(next)
    })
    // An answer that was overtaken by a change is old.
    const first = (next: Choices | null) => { if (here && !newer) setKept(next) }
    void listening.then(choices.status).then(first, () => first(null))
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return kept
}
