import { describe, expect, it } from 'vitest'
import { fromBase64, read, soundCodec, videoCodec, videoHeader } from './media'

const record = (...bytes: number[]) => new Uint8Array(bytes).buffer
/** How a key picture of the video hardware of a real PC begins. */
const key = Uint8Array.from([
  0, 0, 0, 1, 0x67, 0x64, 0x00, 0x32, 0xac, 0xb4, 0x03, 0xc0, 0x12, 0xf6, 0x02, 0xd4,
  0, 0, 0, 1, 0x68, 0xef, 0x3c, 0xb0, 0, 0, 0, 1, 0x65, 0x88, 0x82, 0x04,
])

describe('Media records', () => {
  it('reads a picture', () => {
    const picture = read(record(1, 0x01, 0x02, 0x03, 0x04, 1, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 1, 0x67))
    expect(picture).toEqual({ kind: 'picture', id: 0x01020304, key: true, data: new Uint8Array([0, 0, 0, 1, 0x67]) })
    expect(read(record(1, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 5))).toMatchObject({ id: 9, key: false })
  })

  it('reads sound and its format', () => {
    expect(read(record(2, 0, 0, 0, 0, 0, 0, 1, 0, 7, 8))).toEqual({ kind: 'sound', at: 256, data: new Uint8Array([7, 8]) })
    const format = { rate: 48000, channels: 2, config: 'EZA=' }
    const text = new TextEncoder().encode(JSON.stringify(format))
    expect(read(record(3, ...text))).toEqual({ kind: 'format', format })
  })

  it('knows when to start over', () => {
    expect(read(record(4))).toEqual({ kind: 'restart' })
  })

  it('leaves out what is damaged or new', () => {
    for (const bytes of [[], [0], [1, 2, 3], [2, 0], [3, 0x7b], [9, 9, 9]]) expect(read(record(...bytes)), String(bytes)).toBeNull()
  })
})

describe('Formats', () => {
  it('are read from the picture itself', () => {
    const header = videoHeader(key)
    expect(header).toMatch(/^67640032acb403c012f602d4(00)?$/)
    expect(videoCodec(header!)).toBe('avc1.640032')
  })

  it('are found after other parts and with short marks between them', () => {
    expect(videoHeader(Uint8Array.from([0, 0, 0, 1, 9, 0xf0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0, 0, 1, 0x65, 1]))).toBe('6742c01f')
  })

  it('are missing in a picture that is no key picture or damaged', () => {
    expect(videoHeader(Uint8Array.from([0, 0, 0, 1, 0x41, 1, 2, 3, 4]))).toBeNull()
    expect(videoHeader(Uint8Array.from([0, 0, 1, 0x67, 0x64]))).toBeNull()
    expect(videoHeader(new Uint8Array())).toBeNull()
  })

  it('of sound come from its description', () => {
    expect(soundCodec(fromBase64('EZA='))).toBe('mp4a.40.2')
    expect(soundCodec(new Uint8Array())).toBe('mp4a.40.0')
  })
})
