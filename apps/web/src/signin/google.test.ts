import { describe, expect, it } from 'vitest'
import { googleSignIn } from './google'

describe('Google sign-in', () => {
  it('says when signing in is not set up and loads nothing', async () => {
    const signIn = googleSignIn('')
    expect(signIn.configured).toBe(false)
    await expect(signIn.yes()).rejects.toThrow('not-configured')
    expect(document.querySelector('script')).toBeNull()
  })

  it('uses only Google’s script and returns the token in memory', async () => {
    const signIn = googleSignIn('public-client-id')
    const waiting = signIn.yes()
    const element = document.querySelector<HTMLScriptElement>('script')!
    expect(element.src).toBe('https://accounts.google.com/gsi/client')
    window.google = {
      accounts: {
        oauth2: {
          initTokenClient: options => {
            expect(options.client_id).toBe('public-client-id')
            expect(options.scope).toBe('https://www.googleapis.com/auth/drive.appdata')
            return { requestAccessToken: () => options.callback({ access_token: 'secret', expires_in: 3600 }) }
          },
        },
      },
    }
    element.onload!({} as Event)
    await expect(waiting).resolves.toMatchObject({ token: 'secret' })
    expect(element.src).not.toContain('secret')
    delete window.google
    element.remove()
  })
})
