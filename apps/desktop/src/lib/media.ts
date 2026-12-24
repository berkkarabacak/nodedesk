// Pictures and sound as the native half passes them on, see docs/one-app.md.

type Bytes = Uint8Array<ArrayBuffer>

export type SoundFormat = { rate: number; channels: number; config: string }
export type Picture = { kind: 'picture'; id: number; key: boolean; data: Bytes }
export type Packet = { kind: 'sound'; at: number; data: Bytes }
export type Media = Picture | Packet | { kind: 'format'; format: SoundFormat } | { kind: 'restart' }

/** Null for a record that is damaged or of a newer kind. */
export function read(record: ArrayBuffer): Media | null {
  const bytes = new Uint8Array(record)
  const view = new DataView(record)
  switch (bytes[0]) {
    case 1:
      if (bytes.length < 14) return null
      return { kind: 'picture', id: view.getUint32(1), key: (bytes[5] & 1) === 1, data: bytes.subarray(14) }
    case 2:
      if (bytes.length < 9) return null
      return { kind: 'sound', at: Number(view.getBigUint64(1)), data: bytes.subarray(9) }
    case 3:
      try {
        return { kind: 'format', format: JSON.parse(new TextDecoder().decode(bytes.subarray(1))) }
      } catch {
        return null
      }
    case 4:
      return { kind: 'restart' }
    default:
      return null
  }
}

/** Where the next mark 0 0 1 is, or the end. Every part of a picture follows such a mark. */
function mark(picture: Uint8Array, from: number): number {
  for (let i = from; i + 3 < picture.length; i++) {
    if (picture[i] === 0 && picture[i + 1] === 0 && picture[i + 2] === 1) return i
  }
  return picture.length
}

/** The part of a key picture that describes the format, in hexadecimal. A new one needs a new decoder. */
export function videoHeader(picture: Uint8Array): string | null {
  for (let at = mark(picture, 0) + 3; at < picture.length; at = mark(picture, at) + 3) {
    if ((picture[at] & 31) !== 7) continue
    const header = picture.subarray(at, mark(picture, at))
    return header.length < 4 ? null : [...header].map(byte => byte.toString(16).padStart(2, '0')).join('')
  }
  return null
}

/** The name of the format: the three bytes after the first one. */
export const videoCodec = (header: string) => 'avc1.' + header.slice(2, 8)

/** The first five bits say which kind of AAC it is. */
export const soundCodec = (config: Uint8Array) => `mp4a.40.${(config[0] ?? 0) >> 3}`

export const fromBase64 = (text: string): Bytes => Uint8Array.from(atob(text), letter => letter.charCodeAt(0))
