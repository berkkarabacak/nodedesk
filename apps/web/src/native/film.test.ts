import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { RemoteEvent } from '@desktop/lib/remote'
import { FakeLink, fakeEnvironment } from '../test/link'
import { pcIn } from './remote'

class FakeChannel {
  readyState = 'connecting'
  onopen = () => {}
  onclose = () => {}
  onmessage: (event: { data: string }) => void = () => {}
  send = vi.fn()
}

class FakePeer {
  static last: FakePeer
  talk = new FakeChannel()
  receiver = { jitterBufferTarget: null as number | null, getSynchronizationSources: () => [{ rtpTimestamp: 77 }] }
  connectionState = 'new'
  iceGatheringState = 'complete'
  localDescription = { sdp: 'our offer' }
  ontrack: (event: { track: object }) => void = () => {}
  onconnectionstatechange = () => {}
  onicegatheringstatechange = () => {}
  setLocalDescription = vi.fn(() => Promise.resolve())
  setRemoteDescription = vi.fn(() => Promise.resolve())
  close = vi.fn()
  constructor() { FakePeer.last = this }
  createDataChannel() { return this.talk }
  addTransceiver() { return { receiver: this.receiver } }
}

const want = { width: 800, height: 600, fps: 60, sound: true }

async function connect(film = true) {
  const link = new FakeLink()
  link.dated = vi.fn((json: string) => `dated ${json}`)
  const other = pcIn(7, fakeEnvironment(link))
  const events: RemoteEvent[] = []
  await other.connect('b'.repeat(64), want, event => events.push(event), () => {})
  link.message(JSON.stringify({ t: 'welcome', displays: [], display: 0, film }))
  await vi.waitFor(() => { if (film) expect(said(link, 'film')).toHaveLength(1) })
  return { link, other, events }
}

const said = (link: FakeLink, t: string) => link.send.mock.calls.map(([json]) => JSON.parse(json)).filter(one => one.t === t)
const cursor = (x: number) => JSON.stringify({ t: 'cursor', x, y: 1, shown: true })

describe('the short way', () => {
  let frame: ((now: number, about: object) => void) | undefined
  beforeEach(() => {
    vi.stubGlobal('RTCPeerConnection', FakePeer)
    vi.stubGlobal('MediaStream', class {})
    HTMLVideoElement.prototype.play = () => Promise.resolve()
    HTMLVideoElement.prototype.requestVideoFrameCallback = told => { frame = told as typeof frame; return 1 }
    Object.defineProperty(HTMLVideoElement.prototype, 'srcObject', { configurable: true, writable: true, value: null })
  })
  afterEach(() => { vi.stubGlobal('RTCPeerConnection', undefined) })

  it('is offered only to a PC that knows it', async () => {
    const { link } = await connect(false)
    expect(said(link, 'film')).toHaveLength(0)
  })

  it('takes over when it works, without changing the order of anything', async () => {
    const { link, other, events } = await connect()
    expect(said(link, 'film')).toEqual([{ t: 'film', offer: 'our offer' }])
    link.message(JSON.stringify({ t: 'film', answer: 'their answer' }))
    expect(FakePeer.last.setRemoteDescription).toHaveBeenCalledWith({ type: 'answer', sdp: 'their answer' })

    await other.send({ t: 'pause', on: true })
    FakePeer.last.talk.readyState = 'open'
    FakePeer.last.talk.onopen()
    await other.send({ t: 'pause', on: false })
    expect(link.send.mock.calls.slice(-2).map(([json]) => JSON.parse(json))).toEqual([{ t: 'pause', on: true }, { t: 'direct' }])
    expect(FakePeer.last.talk.send).toHaveBeenCalledWith('dated {"t":"pause","on":false}')

    // What the PC says over the short way waits until everything from the long way is there.
    events.length = 0
    FakePeer.last.talk.onmessage({ data: cursor(2) })
    link.message(cursor(1))
    link.message(JSON.stringify({ t: 'direct' }))
    FakePeer.last.talk.onmessage({ data: cursor(3) })
    expect(events.flatMap(event => event.e === 'message' && event.message.t === 'cursor' ? [event.message.x] : [])).toEqual([1, 2, 3])
    expect(events).toContainEqual(expect.objectContaining({ e: 'stats', direct: true }))
  })

  it('sends long messages the long way', async () => {
    const { link, other } = await connect()
    FakePeer.last.talk.onopen()
    await other.send({ t: 'clipboard', text: 'a'.repeat(20_000) })
    expect(said(link, 'clipboard')).toHaveLength(1)
    expect(FakePeer.last.talk.send).not.toHaveBeenCalled()
  })

  it('shows every picture and says which one, also where the browser does not tell', async () => {
    const { events } = await connect()
    const { talk } = FakePeer.last
    talk.readyState = 'open'
    talk.onopen()
    FakePeer.last.ontrack({ track: {} })
    frame!(0, { rtpTimestamp: 5 })
    frame!(0, {})
    expect(events.filter(event => event.e === 'film')).toHaveLength(2)
    expect(talk.send.mock.calls).toEqual([['{"stamp":5}'], ['{"stamp":77}']])
  })

  it('goes on the long way if it never works, and ends if it breaks', async () => {
    const first = await connect()
    FakePeer.last.connectionState = 'failed'
    FakePeer.last.onconnectionstatechange()
    await first.other.send({ t: 'pause', on: true })
    expect(said(first.link, 'pause')).toHaveLength(1)
    expect(first.events.filter(event => event.e === 'link')).toHaveLength(0)

    const second = await connect()
    FakePeer.last.talk.onopen()
    FakePeer.last.talk.onclose()
    expect(second.events.at(-1)).toEqual({ e: 'link', state: 'ended', why: 'unreachable' })
    expect(second.link.close).toHaveBeenCalled()
  })

  it('ends with the connection', async () => {
    const { other } = await connect()
    await other.disconnect()
    expect(FakePeer.last.close).toHaveBeenCalled()
  })
})
