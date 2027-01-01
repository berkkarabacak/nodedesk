import { afterEach, describe, expect, it, vi } from 'vitest'
import { browserName, Entry } from './entry'
import { pretendDrive } from './signin/pretend'
import { googleDrive } from './signin/google'
import { HOUR } from './signin/access'
import { Keeper } from './signin/keeper'
import { endConnections, setEntryDrive, setEntryUntil } from './native/remote'
import { FakeLink, fakeEnvironment } from './test/link'

const NOW = 1_700_000_000_000
const ID = 'a'.repeat(64)

function reset() {
  endConnections()
  pretendDrive.files.clear()
  pretendDrive.removed.length = 0
}

afterEach(() => {
  reset()
  setEntryDrive(googleDrive)
  setEntryUntil(0)
})

describe('temporary browser entry', () => {
  it('creates exactly the allowed properties and caps the hour at 60 minutes', async () => {
    const entry = new Entry(pretendDrive, () => NOW)
    entry.configure('secret', NOW + 2 * HOUR)
    const leave = await entry.enter(ID, NOW + 3 * HOUR)
    const [file, created] = [...pretendDrive.files.entries()][0]
    expect(created.token).toBe('secret')
    expect(created.properties).toEqual({ browser: ID, name: 'Browser', until: String(NOW / 1000 + 3600) })
    expect(Object.keys(created.properties)).not.toContain('id')
    expect(Object.keys(created.properties)).not.toContain('platform')
    expect(Object.keys(created.properties)).not.toContain('machine')
    expect(Object.values(created.properties).every(value => typeof value === 'string')).toBe(true)
    await leave(false)
    await leave(false)
    expect(pretendDrive.files.size).toBe(0)
    expect(pretendDrive.removed).toEqual([{ file, token: 'secret', keepalive: false }])
  })

  it('never lets the entry outlive the Google token', async () => {
    const entry = new Entry(pretendDrive, () => NOW)
    entry.configure('secret', NOW + 10 * 60 * 1000)
    await entry.enter(ID, NOW + 2 * HOUR)
    const [{ properties }] = [...pretendDrive.files.values()]
    expect(properties.until).toBe(String(NOW / 1000 + 600))
  })

  it('refuses an invalid key or an already expired entry without creating a file', async () => {
    const entry = new Entry(pretendDrive, () => NOW)
    entry.configure('secret', NOW + HOUR)
    await expect(entry.enter('wrong', NOW + HOUR)).rejects.toThrow('failed')
    entry.configure('secret', NOW - 1)
    await expect(entry.enter(ID, NOW + HOUR)).rejects.toThrow('ended')
    expect(pretendDrive.files.size).toBe(0)
  })

  it('uses a short, safe name without naming other products', () => {
    expect(browserName('Windows')).toBe('Browser on Windows')
    expect(browserName('Android')).toBe('Browser on Android')
    expect(browserName('Something else')).toBe('Browser')
    expect(browserName('Windows\n')).not.toMatch(/[\n\r]/)
  })

  it('deletes the entry at sign-out', async () => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW)
    const entry = new Entry(pretendDrive)
    const keeper = new Keeper(() => {}, (until, token) => {
      setEntryUntil(until, token)
      entry.configure(token, until)
    }, () => Date.now())
    keeper.accept({ token: 'secret', until: NOW + HOUR })
    const link = new FakeLink()
    const environment = { ...fakeEnvironment(link), until: () => keeper.until, enter: (id: string, until: number) => entry.enter(id, until) }
    const { pcIn } = await import('./native/remote')
    await pcIn(1, environment).connect('b'.repeat(64), { width: 1, height: 1, fps: 60, sound: true }, () => {}, () => {})
    expect(pretendDrive.files.size).toBe(1)
    keeper.end()
    await vi.waitFor(() => expect(pretendDrive.files.size).toBe(0))
    expect(pretendDrive.removed[0].keepalive).toBe(false)
  })

  it('deletes with keepalive when the page closes, even while creation is pending', async () => {
    vi.useFakeTimers()
    vi.setSystemTime(NOW)
    const entry = new Entry(pretendDrive)
    const keeper = new Keeper(() => {}, (until, token) => entry.configure(token, until), () => Date.now())
    keeper.accept({ token: 'secret', until: NOW + HOUR })
    const unlisten = keeper.listen(window)
    const link = new FakeLink()
    let created = false
    let finishCreate = () => {}
    const slowDrive = {
      ...pretendDrive,
      create: (token: string, properties: Record<string, string>) => new Promise<string>(resolve => {
        created = true
        finishCreate = () => resolve(pretendDrive.create(token, properties))
      }),
    }
    const temporary = new Entry(slowDrive)
    temporary.configure('secret', NOW + HOUR)
    const environment = {
      ...fakeEnvironment(link),
      until: () => keeper.until,
      enter: (id: string, until: number) => temporary.enter(id, until),
    }
    const { pcIn } = await import('./native/remote')
    const other = pcIn(1, environment)
    const waiting = other.connect('b'.repeat(64), { width: 1, height: 1, fps: 60, sound: true }, () => {}, () => {})
    await Promise.resolve()
    window.dispatchEvent(new Event('pagehide'))
    await other.disconnect()
    finishCreate()
    await waiting
    unlisten()
    expect(created).toBe(true)
    await vi.waitFor(() => expect(pretendDrive.removed).toHaveLength(1))
    expect(pretendDrive.removed[0].keepalive).toBe(true)
    expect(pretendDrive.files.size).toBe(0)
  })
})
