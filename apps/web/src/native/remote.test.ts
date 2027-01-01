import { describe, expect, it, vi } from 'vitest'
import type { RemoteEvent, ToViewer } from '@desktop/lib/remote'
import { endConnections, pcIn, setEntryUntil } from './remote'
import { FakeLink, fakeEnvironment } from '../test/link'

const want = { width: 800, height: 600, fps: 60, sound: true }

async function connect(link = new FakeLink()) {
  const enter = vi.fn(() => Promise.resolve(() => Promise.resolve()))
  const environment = fakeEnvironment(link, enter)
  const other = pcIn(7, environment)
  const events: RemoteEvent[] = []
  const media: ArrayBuffer[] = []
  await other.connect('b'.repeat(64), want, event => events.push(event), record => media.push(record))
  return { link, other, events, media, enter }
}

describe('browser adapter', () => {
  it('opens WebLink, enters the temporary id, and sends a browser hello', async () => {
    const { link, enter } = await connect()
    expect(link.connect).toHaveBeenCalledWith('b'.repeat(64))
    expect(enter).toHaveBeenCalledWith('a'.repeat(64), 123_456)
    const hello = JSON.parse(link.send.mock.calls[0][0])
    expect(hello).toMatchObject({
      t: 'hello', version: 1, name: 'Browser', platform: 'browser', width: 800, height: 600, fps: 60,
      sound: true, files: false, copied: false, pastes: false, mends: true,
    })
    expect(link.send.mock.calls[0][0]).not.toContain('token')
  })

  it('passes on messages and media but hides native-only capabilities', async () => {
    const { link, events, other } = await connect()
    const welcome: ToViewer = {
      t: 'welcome', displays: [], display: 0, files: true, door: true, copied: true, marked: true,
      microphone: true, cable: true, check: true, quiet: true, dark: true,
    }
    link.message(JSON.stringify(welcome))
    link.message(JSON.stringify({ t: 'files', offer: 1, files: [] }))
    link.message(JSON.stringify({ t: 'helper', state: 'ready' }))
    link.message(JSON.stringify({ t: 'microphone', on: true }))
    expect(events).toHaveLength(1)
    expect(events[0]).toMatchObject({
      e: 'message', message: {
        t: 'welcome', files: false, door: false, copied: false, marked: false,
        microphone: false, cable: false, check: false, quiet: true, dark: true,
      },
    })
    link.state(JSON.stringify({ e: 'link', state: 'connected' }))
    expect(events.at(-1)).toMatchObject({ e: 'stats', direct: false, detour: 'other' })
    await other.send({ t: 'pause', on: true })
    expect(JSON.parse(link.send.mock.calls.at(-1)![0])).toEqual({ t: 'pause', on: true })
    await other.send({ t: 'display', id: 2 })
    await other.send({ t: 'quality', level: 'sharp' })
    expect(link.send.mock.calls.slice(-2).map(([json]) => JSON.parse(json))).toEqual([
      { t: 'display', id: 2 }, { t: 'quality', level: 'sharp' },
    ])
    await other.shown(9)
    expect(link.shown).toHaveBeenCalledWith(9)
  })

  it('copies each media record into an ArrayBuffer', async () => {
    const { link, media } = await connect()
    link.media(Uint8Array.from([1, 2, 3, 255]))
    expect([...new Uint8Array(media[0])]).toEqual([1, 2, 3, 255])
  })

  it('keeps text clipboard messages and never makes a file board', async () => {
    const { link, events, other } = await connect()
    link.message(JSON.stringify({ t: 'clipboard', text: 'hello' }))
    expect(events.some(event => event.e === 'board')).toBe(true)
    expect(await other.board()).toMatchObject({ kind: 'text', text: 'hello', letters: 5, here: false })
  })

  it('closes and frees keys on disconnect and when everything ends', async () => {
    const one = await connect()
    const two = await connect(new FakeLink())
    await one.other.disconnect()
    expect(one.link.close).toHaveBeenCalledOnce()
    expect(one.link.free).toHaveBeenCalledOnce()
    endConnections()
    expect(two.link.close).toHaveBeenCalledOnce()
    expect(two.link.free).toHaveBeenCalledOnce()
    setEntryUntil(0)
  })

  it('does not send commands that a PC refuses from a browser', async () => {
    const { link, other } = await connect()
    const before = link.send.mock.calls.length
    await other.send({ t: 'choose', kind: 'speaker', id: 'one' })
    await other.send({ t: 'cable' })
    await other.send({ t: 'check', on: true })
    await other.send({ t: 'helper', order: { k: 'stop' } })
    expect(link.send.mock.calls.length).toBe(before)
    await other.give(['one'])
    await other.save(1)
    expect(link.send.mock.calls.length).toBe(before)
  })

  it('makes unsupported native calls harmless', async () => {
    const { other } = await connect()
    await expect(other.speak(16_000)).resolves.toBeUndefined()
    await expect(other.say(new Int16Array())).resolves.toBe(false)
    await expect(other.out()).resolves.toBe(false)
    await expect(other.take(() => {}, () => {})).resolves.toBe(false)
  })
})
