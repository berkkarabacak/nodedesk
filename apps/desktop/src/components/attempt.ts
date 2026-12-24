import { useState } from 'react'
import { sentence } from '../lib/remote'

export type Attempt = (action: () => Promise<unknown>) => Promise<boolean>

/** Runs commands of the native half one at a time and keeps what went wrong. */
export function useAttempt() {
  const [problem, setProblem] = useState('')
  const [busy, setBusy] = useState(false)
  const attempt: Attempt = async action => {
    setProblem('')
    setBusy(true)
    try {
      await action()
      return true
    } catch (error) {
      setProblem(sentence(error))
      return false
    } finally {
      setBusy(false)
    }
  }
  return { problem, busy, attempt, setProblem }
}
