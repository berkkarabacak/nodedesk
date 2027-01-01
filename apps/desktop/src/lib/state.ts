import { useEffect, useState } from 'react'
import { thisPc, type Remote } from './remote'

/** The state of this PC. Null until it is known. */
export function useRemote(): Remote | null {
  const [remote, setRemote] = useState<Remote | null>(null)
  useEffect(() => {
    let here = true
    const tell = (next: Remote) => here && setRemote(next)
    const listening = thisPc.onChange(tell)
    void listening.then(thisPc.status).then(tell, () => {})
    return () => {
      here = false
      void listening.then(stop => stop(), () => {})
    }
  }, [])
  return remote
}
