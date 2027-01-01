import { HOUR, type SignIn } from './access'

const SCRIPT = 'https://accounts.google.com/gsi/client'
const SCOPE = 'https://www.googleapis.com/auth/drive.appdata'
const FILES = 'https://www.googleapis.com/drive/v3/files'
/** The page in the project of NodeDesk at Google. Everybody can read it there too, and it counts only for the website of NodeDesk. */
const CLIENT = '1091554226293-ik4sej3m8qm0o9pchvsicda8jg49dgje.apps.googleusercontent.com'
const FIELDS = 'nextPageToken,files(id,properties,modifiedTime)'
const LONGEST = 4 << 20

export type DriveFile = {
  id: string
  properties?: Record<string, string>
  modifiedTime?: string
}
export type DrivePage = { files?: DriveFile[]; nextPageToken?: string }

/** The only requests to Google. Tests replace this object with an in-memory one. */
export type GoogleDrive = {
  list: (token: string, next?: string) => Promise<DrivePage>
  create: (token: string, properties: Record<string, string>) => Promise<string>
  remove: (token: string, file: string, keepalive: boolean) => Promise<void>
}

async function ask<T>(token: string, address: string, method: string, body?: object, keepalive = false): Promise<T> {
  const headers: Record<string, string> = { Authorization: `Bearer ${token}` }
  if (body) headers['Content-Type'] = 'application/json'
  const response = await fetch(address, {
    method, headers, body: body ? JSON.stringify(body) : undefined, cache: 'no-store', keepalive,
  })
  if (response.status === 401) throw new Error('ended')
  if (!response.ok) throw new Error('failed')
  const answer = await response.arrayBuffer()
  if (answer.byteLength > LONGEST) throw new Error('failed')
  return (answer.byteLength ? JSON.parse(new TextDecoder().decode(answer)) : {}) as T
}

/** `files` is where the list is. Only development looks for it at a pretended Google. */
export const driveAt = (files: string): GoogleDrive => ({
  async list(token, next = '') {
    const query = new URLSearchParams({ spaces: 'appDataFolder', pageSize: '1000', fields: FIELDS })
    if (next) query.set('pageToken', next)
    return ask<DrivePage>(token, `${files}?${query}`, 'GET')
  },
  async create(token, properties) {
    const body = { name: 'device', parents: ['appDataFolder'], properties }
    const file = await ask<{ id?: string }>(token, `${files}?fields=id`, 'POST', body, true)
    if (!file.id) throw new Error('failed')
    return file.id
  },
  async remove(token, file, keepalive) {
    if (!/^[a-zA-Z0-9_-]+$/.test(file)) throw new Error('failed')
    await ask(token, `${files}/${file}`, 'DELETE', undefined, keepalive)
  },
})

export const googleDrive = driveAt(FILES)

type Token = { access_token?: string; expires_in?: number }
type TokenClient = { requestAccessToken: () => void }
type Google = {
  accounts: {
    oauth2: {
      initTokenClient: (options: {
        client_id: string
        scope: string
        callback: (token: Token) => void
        error_callback: () => void
      }) => TokenClient
    }
  }
}

declare global {
  interface Window { google?: Google }
}

let loading: Promise<Google> | null = null

function script(): Promise<Google> {
  if (window.google) return Promise.resolve(window.google)
  if (loading) return loading
  loading = new Promise((resolve, reject) => {
    const element = document.createElement('script')
    element.src = SCRIPT
    element.async = true
    element.dataset.nodedeskSignin = ''
    element.onload = () => window.google ? resolve(window.google) : reject(new Error('unavailable'))
    element.onerror = () => reject(new Error('unavailable'))
    document.head.append(element)
  })
  loading.catch(() => { loading = null })
  return loading
}

/** Google's own token client. The client id is public, but the token stays here in memory. */
export function googleSignIn(clientId: string | undefined = CLIENT): SignIn {
  return {
    configured: !!clientId,
    async yes() {
      if (!clientId) throw new Error('not-configured')
      const google = await script()
      return new Promise((resolve, reject) => {
        google.accounts.oauth2.initTokenClient({
          client_id: clientId,
          scope: SCOPE,
          callback(token) {
            if (!token.access_token) return reject(new Error('failed'))
            const seconds = Math.max(1, token.expires_in ?? HOUR / 1000)
            resolve({ token: token.access_token, until: Date.now() + seconds * 1000 })
          },
          error_callback: () => reject(new Error('cancelled')),
        }).requestAccessToken()
      })
    },
  }
}
