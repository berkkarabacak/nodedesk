import type { Pc } from '../list'
import { HOUR, type SignIn } from './access'
import type { GoogleDrive } from './google'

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

let nextFile = 1

/** An in-memory Google for development and tests. */
export const pretendDrive: GoogleDrive & {
  files: Map<string, { token: string; properties: Record<string, string> }>
  removed: { file: string; token: string; keepalive: boolean }[]
} = {
  files: new Map(),
  removed: [],
  list: () => Promise.resolve({ files: [] }),
  create(token, properties) {
    const file = `pretend-file-${nextFile++}`
    this.files.set(file, { token, properties })
    return Promise.resolve(file)
  },
  remove(token, file, keepalive) {
    this.removed.push({ file, token, keepalive })
    this.files.delete(file)
    return Promise.resolve()
  },
}
