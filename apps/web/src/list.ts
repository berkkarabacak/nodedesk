export type Pc = { id: string; name: string }

type File = {
  id: string
  properties?: Record<string, string>
  modifiedTime?: string
}

type Page = { files?: File[]; nextPageToken?: string }

const ADDRESS = 'https://www.googleapis.com/drive/v3/files'
const FIELDS = 'nextPageToken,files(id,properties,modifiedTime)'
const LONGEST = 4 << 20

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

function device(file: File): Pc | null {
  const properties = file.properties ?? {}
  const id = properties.id ?? ''
  if (!/^[0-9a-f]{64}$/.test(id) || properties.platform !== 'windows') return null
  const name = tidy(properties.called || properties.name || '') || 'PC'
  return { id, name }
}

/** Reads every page, but never writes or keeps the list. */
export async function readPcs(token: string, own = '', ask: typeof fetch = fetch): Promise<Pc[]> {
  const all: File[] = []
  let next = ''
  for (let page = 0; page < 100; page++) {
    const query = new URLSearchParams({ spaces: 'appDataFolder', pageSize: '1000', fields: FIELDS })
    if (next) query.set('pageToken', next)
    const response = await ask(`${ADDRESS}?${query}`, { headers: { Authorization: `Bearer ${token}` }, cache: 'no-store' })
    if (response.status === 401) throw new Error('ended')
    if (!response.ok) throw new Error('failed')
    const body = await response.arrayBuffer()
    if (body.byteLength > LONGEST) throw new Error('failed')
    const page = JSON.parse(new TextDecoder().decode(body)) as Page
    all.push(...(page.files ?? []))
    if (!page.nextPageToken) {
      const newest = [...all].sort((one, other) => (other.modifiedTime ?? '').localeCompare(one.modifiedTime ?? ''))
      const seen = new Set<string>()
      return newest.flatMap(file => {
        const pc = device(file)
        if (!pc || pc.id === own || seen.has(pc.id)) return []
        seen.add(pc.id)
        return [pc]
      })
    }
    next = page.nextPageToken
  }
  throw new Error('failed')
}

/** Temporary entry is pretended until the PC-side rules are ready. */
export async function enter(id: string, until: number): Promise<void> {
  void id
  void until
}
