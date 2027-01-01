import { googleDrive, type DriveFile, type GoogleDrive } from './signin/google'

export type Pc = { id: string; name: string }

function cut(text: string, most: number): string {
  const encoded = new TextEncoder()
  let out = ''
  let bytes = 0
  for (const letter of text) {
    const size = encoded.encode(letter).length
    if (bytes + size > most) break
    out += letter
    bytes += size
  }
  return out
}

/** The same safe name as the native list. */
export function tidy(name: string): string {
  const clean = [...name].filter(letter => {
    const code = letter.codePointAt(0) ?? 0
    return code > 31 && !(code >= 127 && code <= 159) && code !== 0xfffe && code !== 0xffff
  }).join('')
  return cut(clean.trim(), 64).trim()
}

function device(file: DriveFile): Pc | null {
  const properties = file.properties ?? {}
  const id = properties.id ?? ''
  if (!/^[0-9a-f]{64}$/.test(id) || properties.platform !== 'windows') return null
  const name = tidy(properties.called || properties.name || '') || 'PC'
  return { id, name }
}

/** Reads every page, but never keeps the list. */
export async function readPcs(token: string, own = '', drive: GoogleDrive = googleDrive): Promise<Pc[]> {
  const all: DriveFile[] = []
  let next = ''
  for (let page = 0; page < 100; page++) {
    const answer = await drive.list(token, next)
    all.push(...(answer.files ?? []))
    if (!answer.nextPageToken) {
      const newest = [...all].sort((one, other) => (other.modifiedTime ?? '').localeCompare(one.modifiedTime ?? ''))
      const seen = new Set<string>()
      return newest.flatMap(file => {
        const pc = device(file)
        if (!pc || pc.id === own || seen.has(pc.id)) return []
        seen.add(pc.id)
        return [pc]
      })
    }
    next = answer.nextPageToken
  }
  throw new Error('failed')
}
