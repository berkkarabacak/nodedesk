import { readPcs } from '../list'
import { googleDrive, googleSignIn, type GoogleDrive } from './google'
import type { SignIn } from './access'

/** The development-only version disappears when Vite replaces DEV with false. */
export async function signInHere(): Promise<{ access: SignIn; read: typeof readPcs; drive: GoogleDrive }> {
  if (import.meta.env.DEV && import.meta.env.VITE_PRETEND === '1') {
    const { pretendDrive, pretendSignIn, pretendRead } = await import('./pretend')
    return { access: pretendSignIn(), read: pretendRead, drive: pretendDrive }
  }
  return { access: googleSignIn(), read: readPcs, drive: googleDrive }
}
