import { fireEvent } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pretend, usual, type Args } from '../dev/pretend'
import type { View as Look } from './choices'
import { pcIn, type Display, type RemoteEvent, type ToHost } from './remote'
import { beginning, follow, open, type News } from './session'

const screen: Display = { id: 1, name: 'Screen 1', width: 1920, height: 1200, primary: true }
const welcome: RemoteEvent = { e: 'message', message: { t: 'welcome', displays: [screen], display: 1 } }
const connecting: RemoteEvent = { e: 'link', state: 'connecting' }

describe('What happened', () => {
  it('leads to what the page shows', () => {
    let view = follow(beginning, { e: 'link', state: 'connected' })
    view = follow(view, welcome)
    expect(view).toMatchObject({ link: { state: 'connected' }, displays: [screen], display: 1, seen: false })
    view = follow(view, { e: 'seen' })
    view = follow(view, { e: 'message', message: { t: 'screen', state: 'locked' } })
    expect(view).toMatchObject({ seen: true, screen: 'locked' })
    view = follow(view, { e: 'message', message: { t: 'displays', displays: [screen, { ...screen, id: 2 }], display: 2 } })
    expect(view.displays).toHaveLength(2)
    expect(view.display).toBe(2)
    expect(follow(view, { e: 'link', state: 'ended', why: 'off' }).link).toMatchObject({ state: 'ended', why: 'off' })
  })

  it('leads to files that can be saved, and saved again if that did not work', () => {
    const offer = { offer: 3, files: [{ name: 'a.txt', size: 5 }] }
    const files = { e: 'files', job: 'save', name: 'a.txt', nth: 1, count: 1, bytes: 0, size: 5 } as const
    let view = follow(beginning, welcome)
    expect(view.files).toBe(false)
    view = follow(view, { e: 'message', message: { t: 'welcome', displays: [screen], display: 1, files: true } })
    view = follow(view, { e: 'message', message: { t: 'displays', displays: [screen], display: 1 } })
    expect(view.files).toBe(true)
    view = follow(view, { e: 'message', message: { t: 'files', ...offer } })
    expect(view).toMatchObject({ offer, taken: false })
    const taken = follow(follow(view, { e: 'taken' }), { ...files, state: 'moving' })
    expect(taken).toMatchObject({ offer, taken: true, jobs: { save: { state: 'moving' } } })
    expect(follow(taken, { ...files, state: 'done' })).toMatchObject({ offer: null, jobs: { save: { state: 'done' } } })
    expect(follow(taken, { ...files, state: 'failed', why: 'full' })).toMatchObject({ offer, taken: false, jobs: { save: { why: 'full' } } })
    expect(follow(taken, { ...files, state: 'failed', why: 'changed' }).offer).toBeNull()
    const cancelled = follow(taken, { ...files, state: 'failed', why: 'cancelled' })
    expect(cancelled).toMatchObject({ offer, taken: false })
    expect(cancelled.jobs.save).toBeUndefined()
    expect(follow(view, { ...files, job: 'send', state: 'done' }).offer).not.toBeNull()
    // Something else was copied, or the connection is gone.
    expect(follow(view, { e: 'message', message: { t: 'files', offer: 4, files: [] } }).offer).toBeNull()
    expect(follow(view, { e: 'link', state: 'reconnecting' }).offer).toBeNull()
    expect(follow(view, { e: 'dismissed', what: 'offer' }).offer).toBeNull()
  })

  it('leads to what the helper said, once', () => {
    const say = (text: string, first?: boolean): News => ({ e: 'message', message: { t: 'helperLine', who: 'helper', text, first } })
    const now = (state: 'off' | 'ready' | 'working'): News => ({ e: 'message', message: { t: 'helper', state } })
    const texts = ({ helper }: typeof beginning) => helper?.lines.map(({ text }) => text)
    let view = follow(beginning, welcome)
    expect(view.helper).toBeNull()
    view = [now('ready'), say('One', true), now('working'), say('Two')].reduce(follow, view)
    expect(view.helper?.state).toBe('working')
    expect(texts(view)).toEqual(['One', 'Two'])
    // It says all of it again to every device that connects.
    view = follow(follow(view, { e: 'link', state: 'reconnecting' }), { e: 'link', state: 'connected' })
    expect(view.helper).toEqual({ state: 'working', lines: [] })
    view = [now('working'), say('One', true), say('Two'), say('Three')].reduce(follow, view)
    expect(texts(view)).toEqual(['One', 'Two', 'Three'])
    expect(texts(follow(view, say('New', true)))).toEqual(['New'])
  })

  it('says whether the other PC shares its clipboard, for one connection', () => {
    const share = (on: boolean): News => ({ e: 'message', message: { t: 'share', on } })
    expect(beginning.shares).toBe(true)
    const off = follow(beginning, share(false))
    expect(off.shares).toBe(false)
    expect(follow(off, share(true)).shares).toBe(true)
    // It says it again, but only if it still does not.
    expect(follow(off, { e: 'link', state: 'reconnecting' }).shares).toBe(true)
  })

  it('says that the other PC is asleep, until there is a connection', () => {
    const waking = follow(beginning, { e: 'waking' })
    expect([beginning.waking, waking.waking]).toEqual([false, true])
    expect(follow(waking, { e: 'link', state: 'ended', why: 'unreachable' }).waking).toBe(true)
    const there = follow(waking, { e: 'link', state: 'connected' })
    expect(there.waking).toBe(false)
    expect(follow(there, { e: 'waking' }).waking).toBe(false)
  })

  it('says whether the screens of the other PC are black, as long as the person wants that', () => {
    const dark = (on: boolean): News => ({ e: 'message', message: { t: 'dark', on } })
    const wish = follow(beginning, { e: 'dark', on: true })
    expect(wish.dark).toBe('asked')
    expect(follow(wish, dark(false))).toMatchObject({ dark: 'off', lit: { was: false } })
    const black = follow(wish, dark(true))
    // It asks again by itself when the connection is back.
    const broken = follow(follow(black, { e: 'link', state: 'reconnecting' }), { e: 'link', state: 'connected' })
    expect([black.dark, broken.dark, follow(broken, dark(true)).dark]).toEqual(['on', 'asked', 'on'])
    expect(follow(black, dark(false))).toMatchObject({ dark: 'off', lit: { was: true } })
    const over = follow(black, { e: 'dark', on: false })
    expect(follow(over, dark(false))).toBe(over)
  })

  it('may be something that a newer version knows', () => {
    expect(follow(beginning, { e: 'stats' } as never)).toBe(beginning)
    expect(follow(beginning, { e: 'message', message: { t: 'clipboard' } } as never)).toBe(beginning)
  })
})

describe('A connection', () => {
  let resize: () => void
  let told: News[]
  let sent: ToHost[]
  let other: Args
  let pc: ReturnType<typeof pretend>
  let room: HTMLElement

  const enlarge = (width: number, height: number) => {
    room.getBoundingClientRect = () => ({ width, height, left: 0, top: 0 }) as DOMRect
  }
  let field: HTMLTextAreaElement
  function begin(look: Look = { quality: 'auto', sound: true }) {
    field = document.createElement('textarea')
    const element = <K extends keyof HTMLElementTagNameMap>(name: K) => document.createElement(name)
    const parts = { room, frame: element('div'), canvas: element('canvas'), field, arrow: element('img') }
    return open(pcIn(1), 'office', parts, { whole: () => false, touchpad: () => false, look, handed: false, onLost: () => {} }, news => told.push(news))
  }

  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', class {
      constructor(tell: () => void) { resize = tell }
      observe() {}
      disconnect() {}
    })
    room = document.createElement('main')
    enlarge(1000, 800)
    told = []
    sent = []
    pc = pretend(usual, args => {
      other = args
      return { take: message => sent.push(message), shown() {}, stop() {} }
    })
  })
  const connected = () => vi.waitFor(() => expect(pc.calls.map(([name]) => name)).toContain('computer_connect'))

  it('asks for pictures that fit into the window', async () => {
    begin()
    await connected()
    expect(other).toMatchObject({ id: 'office', width: 1000, height: 800, fps: 60, sound: true })
  })

  it('does not listen to the last word of an earlier one', async () => {
    begin()
    await connected()
    other.events.onmessage({ e: 'link', state: 'ended', why: 'closed' })
    expect(told).toEqual([])
    other.events.onmessage(connecting)
    other.events.onmessage(welcome)
    expect(told).toEqual([connecting, welcome])
  })

  it('tells what is wrong when it cannot even begin', async () => {
    pc.answers.computer_connect = () => { throw 'This PC cannot connect to itself. Choose another PC.' }
    begin()
    await vi.waitFor(() => expect(told).toEqual([{ e: 'failed', sentence: 'This PC cannot connect to itself. Choose another PC.' }]))
  })

  it('asks for other pictures when the window has kept a new size for a moment', async () => {
    begin()
    await connected()
    other.events.onmessage(connecting)
    other.events.onmessage(welcome)
    vi.useFakeTimers()
    enlarge(1500, 900)
    resize()
    await vi.advanceTimersByTimeAsync(300)
    enlarge(1600, 1100)
    resize()
    await vi.advanceTimersByTimeAsync(300)
    expect(sent).toEqual([])
    await vi.advanceTimersByTimeAsync(200)
    expect(sent).toEqual([{ t: 'size', width: 1600, height: 1100 }])
    // In a window that is only wider, the picture would be the same.
    enlarge(1900, 1000)
    resize()
    await vi.advanceTimersByTimeAsync(500)
    expect(sent).toHaveLength(1)
  })

  it('asks again when another screen needs the size that the one before did not', async () => {
    begin()
    await connected()
    const small = { ...screen, width: 800, height: 600 }
    const both = [small, { ...screen, id: 2 }]
    other.events.onmessage(connecting)
    other.events.onmessage({ e: 'message', message: { t: 'welcome', displays: both, display: 1 } })
    vi.useFakeTimers()
    enlarge(1900, 1100)
    resize()
    await vi.advanceTimersByTimeAsync(500)
    expect(sent).toEqual([])
    other.events.onmessage({ e: 'message', message: { t: 'displays', displays: both, display: 2 } })
    await vi.advanceTimersByTimeAsync(0)
    expect(sent).toEqual([{ t: 'size', width: 1900, height: 1100 }])
    other.events.onmessage({ e: 'message', message: { t: 'displays', displays: both, display: 2 } })
    await vi.advanceTimersByTimeAsync(500)
    expect(sent).toHaveLength(1)
  })

  it('begins with the picture and the sound that somebody chose before', async () => {
    begin({ quality: 'saver', sound: false })
    await connected()
    expect(other.sound).toBe(false)
    await vi.waitFor(() => expect(sent).toEqual([{ t: 'quality', level: 'saver' }]))
    // The other PC hears of it before anything else happens.
    expect(pc.calls.map(([name]) => name).slice(0, 2)).toEqual(['computer_connect', 'computer_send'])
  })

  it('says only what is different now', async () => {
    const session = begin()
    await connected()
    session.look({ quality: 'auto', sound: true })
    session.look({ quality: 'auto', sound: false })
    session.look({ quality: 'sharp', sound: false })
    session.look({ quality: 'sharp', sound: true })
    await vi.waitFor(() => expect(sent).toEqual([{ t: 'sound', on: false }, { t: 'quality', level: 'sharp' }, { t: 'sound', on: true }]))
  })

  it('lets go of keys and buttons when it breaks and when the person leaves', async () => {
    const session = begin()
    await connected()
    other.events.onmessage(connecting)
    other.events.onmessage({ e: 'link', state: 'connected' })
    sent.length = 0
    const down = () => {
      fireEvent.pointerDown(field, { buttons: 1 })
      fireEvent.keyDown(field, { key: 'Tab', code: 'Tab', keyCode: 9 })
    }
    const events = () => sent.flatMap(message => (message.t === 'input' ? [message.event] : []))
    down()
    other.events.onmessage({ e: 'link', state: 'reconnecting' })
    await vi.waitFor(() => expect(events().at(-1)).toEqual({ k: 'release' }))
    // What was down is forgotten, so lifting it later says nothing.
    other.events.onmessage({ e: 'link', state: 'connected' })
    const before = events().length
    fireEvent.keyUp(field, { key: 'Tab', code: 'Tab', keyCode: 9 })
    down()
    await vi.waitFor(() => expect(events().at(-1)).toMatchObject({ k: 'key', down: true }))
    expect(events().slice(before).filter(event => 'down' in event && !event.down)).toEqual([])
    session.close()
    await vi.waitFor(() => expect(events().at(-1)).toEqual({ k: 'release' }))
    await vi.waitFor(() => expect(pc.calls.at(-1)?.[0]).toBe('computer_disconnect'))
  })

  it('is over when the person leaves', async () => {
    const session = begin()
    await connected()
    session.close()
    other.events.onmessage(connecting)
    other.media.onmessage(new Uint8Array([4]).buffer)
    expect(told).toEqual([])
    await vi.waitFor(() => expect(pc.calls.at(-1)?.[0]).toBe('computer_disconnect'))
  })
})
