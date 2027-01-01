import { HOUR, type SignIn } from './access'

const SCRIPT = 'https://accounts.google.com/gsi/client'
const SCOPE = 'https://www.googleapis.com/auth/drive.appdata'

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
export function googleSignIn(clientId = import.meta.env.VITE_GOOGLE_CLIENT_ID): SignIn {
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
