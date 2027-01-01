import { readPcs } from '../list'
import { googleSignIn } from './google'
import type { SignIn } from './access'

/** The development-only version disappears when Vite replaces DEV with false. */
export async function signInHere(): Promise<{ access: SignIn; read: typeof readPcs }> {
  if (import.meta.env.DEV && import.meta.env.VITE_PRETEND === '1') {
    const { pretendSignIn, pretendRead } = await import('./pretend')
    return { access: pretendSignIn(), read: pretendRead }
  }
  return { access: googleSignIn(), read: readPcs }
}
