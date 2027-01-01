import { describe, expect, it, vi } from 'vitest'
import { endConnections, pcIn } from '../native/remote'
import { FakeLink, fakeEnvironment } from '../test/link'
import { HOUR } from './access'
import { Keeper } from './keeper'

function keeper(onEnd = vi.fn(), onDeadline = vi.fn()) {
  return { keeper: new Keeper(onEnd, onDeadline, () => Date.now()), onEnd, onDeadline }
}

describe('memory-only access', () => {
  it('ends exactly one hour after the last yes', () => {
    vi.useFakeTimers()
    vi.setSystemTime(100_000)
    const { keeper: access, onEnd, onDeadline } = keeper()
    access.accept({ token: 'first', until: Date.now() + 2 * HOUR })
    expect(onDeadline).toHaveBeenLastCalledWith(100_000 + HOUR, 'first')
    vi.advanceTimersByTime(HOUR / 2)
    access.accept({ token: 'second', until: Date.now() + HOUR })
    vi.advanceTimersByTime(HOUR - 1)
    expect(access.token).toBe('second')
    expect(onEnd).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(access.token).toBeNull()
    expect(onEnd).toHaveBeenCalledOnce()
    expect(onDeadline).toHaveBeenLastCalledWith(0, '')
  })

  it('honours an earlier token expiry', () => {
    vi.useFakeTimers()
    vi.setSystemTime(50_000)
    const { keeper: access, onEnd } = keeper()
    access.accept({ token: 'short', until: 51_000 })
    vi.advanceTimersByTime(1000)
    expect(access.token).toBeNull()
    expect(onEnd).toHaveBeenCalledOnce()
  })

  it('cleans up before an earlier Google token expires', () => {
    vi.useFakeTimers()
    vi.setSystemTime(100_000)
    const { keeper: access, onEnd } = keeper()
    const expires = Date.now() + 30 * 60_000
    access.accept({ token: 'secret', until: expires })
    vi.advanceTimersByTime(29 * 60_000)
    expect(Date.now()).toBeLessThan(expires)
    expect(onEnd).toHaveBeenCalledOnce()
    expect(access.token).toBeNull()
  })

  it('forgets the token and frees every key at sign-out', async () => {
    vi.useFakeTimers()
    const { keeper: access } = keeper()
    access.accept({ token: 'secret', until: Date.now() + HOUR })
    const link = new FakeLink()
    const other = pcIn(1, fakeEnvironment(link))
    await other.connect('b'.repeat(64), { width: 1, height: 1, fps: 60, sound: false }, () => {}, () => {})
    access.end()
    expect(access.token).toBeNull()
    expect(access.until).toBe(0)
    expect(link.close).toHaveBeenCalledOnce()
    expect(link.free).toHaveBeenCalledOnce()
    endConnections()
  })

  it('does the same when the tab closes', () => {
    vi.useFakeTimers()
    const { keeper: access, onEnd } = keeper()
    const unlisten = access.listen(window)
    access.accept({ token: 'secret', until: Date.now() + HOUR })
    window.dispatchEvent(new Event('pagehide'))
    unlisten()
    expect(access.token).toBeNull()
    expect(onEnd).toHaveBeenCalledOnce()
  })

  it('does not accept a yes that arrives after the page ended', async () => {
    const { keeper: access } = keeper()
    let answer: (yes: { token: string; until: number }) => void = () => {}
    const waiting = access.yes({ configured: true, yes: () => new Promise(resolve => { answer = resolve }) })
    access.end()
    answer({ token: 'late', until: Date.now() + HOUR })
    await waiting
    expect(access.token).toBeNull()
  })

  it('stores no secret in storage, cookies, the address, or logs', async () => {
    vi.useFakeTimers()
    const stored = vi.spyOn(Storage.prototype, 'setItem')
    const logged = vi.spyOn(console, 'log').mockImplementation(() => {})
    const warned = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const errored = vi.spyOn(console, 'error').mockImplementation(() => {})
    const pushed = vi.spyOn(history, 'pushState')
    const replaced = vi.spyOn(history, 'replaceState')
    const secret = 'very-secret-token'
    const { keeper: access } = keeper()
    access.accept({ token: secret, until: Date.now() + HOUR })
    const other = pcIn(1, fakeEnvironment(new FakeLink()))
    await other.connect('b'.repeat(64), { width: 1, height: 1, fps: 60, sound: false }, () => {}, () => {})
    access.end()
    expect(stored).not.toHaveBeenCalled()
    expect(localStorage.length).toBe(0)
    expect(sessionStorage.length).toBe(0)
    expect(document.cookie).not.toContain(secret)
    expect(location.href).not.toContain(secret)
    expect(pushed).not.toHaveBeenCalled()
    expect(replaced).not.toHaveBeenCalled()
    for (const call of [...logged.mock.calls, ...warned.mock.calls, ...errored.mock.calls]) {
      expect(call.join(' ')).not.toContain(secret)
    }
  })
})
