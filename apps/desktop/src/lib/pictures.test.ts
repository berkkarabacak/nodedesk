import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Pictures } from './pictures'

/** Stands in for the video decoder of the browser. */
class Decoder {
  static all: Decoder[] = []
  static get last() { return Decoder.all[Decoder.all.length - 1] }
  state = 'unconfigured'
  config?: VideoDecoderConfig
  chunks: EncodedVideoChunkInit[] = []
  constructor(private readonly init: { output: (picture: unknown) => void; error: (error: Error) => void }) { Decoder.all.push(this) }
  configure(config: VideoDecoderConfig) { this.config = config; this.state = 'configured' }
  decode(chunk: EncodedVideoChunkInit) { this.chunks.push(chunk) }
  close() { this.state = 'closed' }
  show(timestamp: number, displayWidth = 640, displayHeight = 400) {
    this.init.output({ timestamp, displayWidth, displayHeight, close() {} })
  }
  fail() { this.state = 'closed'; this.init.error(new Error('Damaged')) }
}

const header = (level: number) => [0, 0, 0, 1, 0x67, 0x64, 0x00, level, 0xac]
const key = (id: number, level = 0x32) =>
  ({ kind: 'picture', id, key: true, data: Uint8Array.from([...header(level), 0, 0, 0, 1, 0x65, 0x88]) }) as const
const change = (id: number) => ({ kind: 'picture', id, key: false, data: Uint8Array.from([0, 0, 0, 1, 0x41, 1]) }) as const

const drawn = vi.fn()
const tell = { shown: vi.fn(), needKey: vi.fn(), resized: vi.fn() }
const answered = () => tell.shown.mock.calls.map(([id]) => id)
let canvas: HTMLCanvasElement
let pictures: Pictures

beforeEach(() => {
  vi.useFakeTimers()
  vi.clearAllMocks()
  Decoder.all = []
  vi.stubGlobal('VideoDecoder', Decoder)
  vi.stubGlobal('EncodedVideoChunk', class { constructor(init: object) { Object.assign(this, init) } })
  canvas = document.createElement('canvas')
  canvas.getContext = (() => ({ drawImage: drawn })) as never
  pictures = new Pictures(canvas, tell)
})

describe('Pictures', () => {
  it('are decoded for the shortest delay and shown as soon as they are ready', () => {
    pictures.take(key(1))
    pictures.take(change(2))
    expect(Decoder.all).toHaveLength(1)
    expect(Decoder.last.config).toEqual({ codec: 'avc1.640032', optimizeForLatency: true, hardwareAcceleration: 'prefer-hardware' })
    expect(Decoder.last.chunks.map(({ type, timestamp }) => [type, timestamp])).toEqual([['key', 1], ['delta', 2]])
    expect(answered()).toEqual([])
    Decoder.last.show(1)
    Decoder.last.show(2)
    expect(drawn).toHaveBeenCalledTimes(2)
    expect(answered()).toEqual([1, 2])
    expect([canvas.width, canvas.height]).toEqual([640, 400])
    expect(tell.resized).toHaveBeenCalledTimes(1)
  })

  it('may change their size at any time', () => {
    pictures.take(key(1))
    Decoder.last.show(1)
    pictures.take(key(2))
    expect(Decoder.all).toHaveLength(1)
    pictures.take(key(3, 0x28))
    expect(Decoder.all).toHaveLength(2)
    expect(Decoder.all[0].state).toBe('closed')
    expect(Decoder.last.config?.codec).toBe('avc1.640028')
    Decoder.last.show(3, 800, 500)
    expect([canvas.width, canvas.height]).toEqual([800, 500])
    expect(tell.resized).toHaveBeenCalledTimes(2)
  })

  it('that nobody can decode are answered, and a key picture is asked for once a second', () => {
    pictures.take(change(1))
    pictures.take(change(2))
    expect(answered()).toEqual([1, 2])
    expect(tell.needKey).toHaveBeenCalledTimes(1)
    vi.advanceTimersByTime(2500)
    expect(tell.needKey).toHaveBeenCalledTimes(3)
    pictures.take(key(3))
    Decoder.last.show(3)
    vi.advanceTimersByTime(5000)
    expect(tell.needKey).toHaveBeenCalledTimes(3)
  })

  it('go on after an error with the next key picture', () => {
    pictures.take(key(1))
    Decoder.last.show(1)
    pictures.take(change(2))
    Decoder.last.fail()
    expect(answered()).toEqual([1, 2])
    expect(tell.needKey).toHaveBeenCalledTimes(1)
    pictures.take(change(3))
    pictures.take(key(4))
    expect(Decoder.all).toHaveLength(2)
    expect(Decoder.last.config?.hardwareAcceleration).toBe('prefer-hardware')
    Decoder.last.show(4)
    expect(answered()).toEqual([1, 2, 3, 4])
  })

  it('are decoded without the video hardware if that never shows one', () => {
    pictures.take(key(1))
    Decoder.last.fail()
    pictures.take(key(2))
    expect(Decoder.last.config?.hardwareAcceleration).toBe('no-preference')
  })

  it('go on when a decoder shows nothing any more and does not say so', () => {
    pictures.take(key(1))
    Decoder.last.show(1)
    vi.advanceTimersByTime(60_000)
    expect(tell.needKey, 'nothing is late while the screen stands still').not.toHaveBeenCalled()
    pictures.take(change(2))
    vi.advanceTimersByTime(1500)
    pictures.take(change(3))
    Decoder.last.show(2)
    vi.advanceTimersByTime(1500)
    expect(tell.needKey, 'it still shows something').not.toHaveBeenCalled()
    vi.advanceTimersByTime(500)
    expect(Decoder.last.state).toBe('closed')
    expect(answered()).toEqual([1, 2, 3])
    expect(tell.needKey).toHaveBeenCalledTimes(1)
    pictures.take(key(4))
    expect(Decoder.all).toHaveLength(2)
    expect(Decoder.last.config?.hardwareAcceleration).toBe('prefer-hardware')
    Decoder.last.show(4)
    vi.advanceTimersByTime(60_000)
    expect(answered()).toEqual([1, 2, 3, 4])
    expect(tell.needKey).toHaveBeenCalledTimes(1)
  })

  it('are decoded without the video hardware if that takes them and never shows one', () => {
    pictures.take(key(1))
    vi.advanceTimersByTime(2000)
    expect(answered()).toEqual([1])
    pictures.take(key(2))
    expect(Decoder.last.config?.hardwareAcceleration).toBe('no-preference')
    pictures.close()
    vi.advanceTimersByTime(60_000)
    expect(tell.needKey).toHaveBeenCalledTimes(1)
  })

  it('without a description of their format are dropped', () => {
    pictures.take({ ...key(1), data: Uint8Array.from([0, 0, 0, 1, 0x65, 0x88]) })
    expect(answered()).toEqual([1])
    expect(tell.needKey).toHaveBeenCalledTimes(1)
  })

  it('of a new connection do not build on old ones', () => {
    pictures.take(key(1))
    pictures.restart()
    expect(Decoder.last.state).toBe('closed')
    pictures.take(change(2))
    expect(answered()).toEqual([2])
    pictures.take(key(3))
    expect(Decoder.all).toHaveLength(2)
  })

  it('are not asked for any more after the end', () => {
    pictures.take(change(1))
    pictures.close()
    vi.advanceTimersByTime(5000)
    expect(tell.needKey).toHaveBeenCalledTimes(1)
  })
})
