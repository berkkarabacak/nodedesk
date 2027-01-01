import type { Pc } from '../list'
import { HOUR, type SignIn } from './access'

/** Only the development entry imports this file. */
export function pretendSignIn(): SignIn {
  return {
    configured: true,
    yes: () => Promise.resolve({ token: 'development-only-token', until: Date.now() + HOUR }),
  }
}

/** A list with one PC, whose id can point at the native connection test. */
export function pretendRead(): Promise<Pc[]> {
  const id = import.meta.env.VITE_PRETEND_PC
  return Promise.resolve([{ id: /^[0-9a-f]{64}$/.test(id ?? '') ? id! : 'a'.repeat(64), name: 'Pretended PC' }])
}
