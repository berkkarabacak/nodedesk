import { describe, expect, it, vi } from 'vitest'
import { googleDrive, googleSignIn } from './google'

describe('Google sign-in', () => {
  it('says when signing in is not set up and loads nothing', async () => {
    const signIn = googleSignIn('')
    expect(signIn.configured).toBe(false)
    await expect(signIn.yes()).rejects.toThrow('not-configured')
    expect(document.querySelector('script')).toBeNull()
  })

  it('creates and deletes a temporary entry with the real request shape', async () => {
    const ask = vi.spyOn(globalThis, 'fetch')
      .mockResolvedValueOnce(new Response(JSON.stringify({ id: 'file-1' }), { status: 200 }))
      .mockResolvedValueOnce(new Response(null, { status: 200 }))
    await googleDrive.create('secret', { browser: 'a'.repeat(64), name: 'Browser', until: '123' })
    const [address, request] = ask.mock.calls[0]
    expect(address).toBe('https://www.googleapis.com/drive/v3/files?fields=id')
    expect(request?.method).toBe('POST')
    expect(request?.keepalive).toBe(true)
    expect(JSON.parse(String(request?.body))).toEqual({
      name: 'device', parents: ['appDataFolder'],
      properties: { browser: 'a'.repeat(64), name: 'Browser', until: '123' },
    })
    await googleDrive.remove('secret', 'file-1', true)
    expect(ask.mock.calls[1][0]).toBe('https://www.googleapis.com/drive/v3/files/file-1')
    expect(ask.mock.calls[1][1]?.method).toBe('DELETE')
    expect(ask.mock.calls[1][1]?.keepalive).toBe(true)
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
