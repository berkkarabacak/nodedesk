import type { Pc } from '../list'
import { HOUR, type SignIn } from './access'
import { driveAt, type GoogleDrive } from './google'

/** Only the development entry imports this file. */
export function pretendSignIn(token = 'development-only-token'): SignIn {
  return {
    configured: true,
    yes: () => Promise.resolve({ token, until: Date.now() + HOUR }),
  }
}

/** With a pretended Google and a pretended PC, both from the examples in `crates`. See docs/development.md. */
export const person = `person:${import.meta.env.VITE_PRETEND_PERSON}`
export const servedDrive = driveAt('/pretend-google/files')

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
