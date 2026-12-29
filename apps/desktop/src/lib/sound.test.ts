import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Sound } from './sound'

/** Stand in for the sound decoder and the speaker of the browser. */
class Decoder {
  static last: Decoder
  state = 'unconfigured'
  config?: AudioDecoderConfig
  constructor(readonly init: { output: (piece: unknown) => void; error: () => void }) { Decoder.last = this }
  configure(config: AudioDecoderConfig) { this.config = config; this.state = 'configured' }
  decode() { this.init.output({ numberOfChannels: 2, numberOfFrames: 1024, sampleRate: 48000, copyTo() {}, close: released }) }
  close() { this.state = 'closed' }
}
class Speaker {
  static last: Speaker
  currentTime = 0
  destination = {}
  constructor(readonly options: AudioContextOptions) { Speaker.last = this }
  createBuffer(_: number, frames: number, rate: number) { return { duration: frames / rate, getChannelData: () => new Float32Array(frames) } }
  close = vi.fn(async () => {})
  sinkId = ''
  setSinkId = vi.fn(async (id: string) => void (this.sinkId = id))
  createAnalyser() { return { fftSize: 4, connect() {}, getFloatTimeDomainData: (samples: Float32Array) => samples.set([0, -0.0316, 0.01, 0]) } }
}
const released = vi.fn()
const started: number[] = []
const PIECE = 1024 / 48000

const format = { rate: 48000, channels: 2, config: 'EZA=' }
const packet = { kind: 'sound', at: 0, data: new Uint8Array(3) } as const

beforeEach(() => {
  released.mockClear()
  started.length = 0
  vi.stubGlobal('AudioDecoder', Decoder)
  vi.stubGlobal('AudioContext', Speaker)
  vi.stubGlobal('EncodedAudioChunk', class {})
  vi.stubGlobal('AudioBufferSourceNode', class { connect() {} start(at: number) { started.push(at) } })
})

describe('Sound', () => {
  it('is decoded as the other PC describes it', () => {
    new Sound().format(format)
    expect(Decoder.last.config).toEqual({
      codec: 'mp4a.40.2', sampleRate: 48000, numberOfChannels: 2, description: Uint8Array.from([0x11, 0x90]),
    })
    expect(Speaker.last.options.sampleRate).toBe(48000)
  })

  it('comes from the chosen loudspeaker, also after the other PC began anew, and says how loud it is', () => {
    const sound = new Sound()
    expect(sound.level()).toBe(0)
    sound.use('headphones')
    sound.format(format)
    expect(Speaker.last.sinkId).toBe('headphones')
    sound.format(format)
    expect(Speaker.last.sinkId).toBe('headphones')
    sound.use('')
    expect(Speaker.last.sinkId).toBe('')
    expect(sound.level()).toBe(50)
  })

  it('is played without gaps, a little later than it comes', () => {
    const sound = new Sound()
    sound.format(format)
    for (let n = 0; n < 5; n++) {
      sound.packet(packet)
      expect(started[n]).toBeCloseTo(0.08 + n * PIECE)
      Speaker.last.currentTime += PIECE
    }
  })

  it('never falls far behind the picture', () => {
    const sound = new Sound()
    sound.format(format)
    for (let n = 0; n < 50; n++) sound.packet(packet)
    expect(Math.max(...started)).toBeLessThanOrEqual(0.12)
    expect(released).toHaveBeenCalledTimes(50)
  })

  it('takes a new breath after a pause', () => {
    const sound = new Sound()
    sound.format(format)
    sound.packet(packet)
    Speaker.last.currentTime = 5
    sound.packet(packet)
    expect(started[1]).toBeCloseTo(5.08)
  })

  it('waits longer where it comes in bursts, so that only one gap is heard', () => {
    const sound = new Sound()
    sound.format(format)
    for (let burst = 0; burst < 20; burst++) {
      for (let n = 0; n < 8; n++) sound.packet(packet)
      Speaker.last.currentTime += 8 * PIECE
    }
    const gaps = started.filter((at, n) => at - (started[n - 1] ?? at) > PIECE + 0.001)
    expect(gaps).toHaveLength(1)
    expect(started.length).toBeGreaterThan(18 * 8)
  })

  it('does not take silence on the other PC for a delay', () => {
    const sound = new Sound()
    sound.format(format)
    sound.packet(packet)
    Speaker.last.currentTime = 0.15
    sound.packet({ ...packet, at: 150_000 })
    expect(started[1]).toBeCloseTo(0.23)
  })

  it('stays away quietly when this PC cannot play it', () => {
    const sound = new Sound()
    vi.stubGlobal('AudioDecoder', undefined)
    sound.format(format)
    sound.packet(packet)
    vi.stubGlobal('AudioDecoder', Decoder)
    sound.format(format)
    Decoder.last.init.error()
    sound.packet(packet)
    expect(started).toEqual([])
    expect(Speaker.last.close).toHaveBeenCalled()
  })

  it('ends when it is turned off', () => {
    const sound = new Sound()
    sound.format(format)
    sound.close()
    sound.packet(packet)
    expect(Decoder.last.state).toBe('closed')
    expect(started).toEqual([])
  })
})
