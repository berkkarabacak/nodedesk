import { describe, expect, it, vi } from 'vitest'
import { enter, readPcs, tidy } from './list'

const id = (letter: string) => letter.repeat(64)
const file = (letter: string, modifiedTime: string, platform = 'windows', name = letter) => ({
  id: `file-${letter}-${modifiedTime}`,
  modifiedTime,
  properties: { id: id(letter), name, platform },
})
const page = (body: unknown) => new Response(JSON.stringify(body), { status: 200 })

describe('read-only device list', () => {
  it('reads every page, shows only PCs, and takes the newest entry once', async () => {
    const ask = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(page({ files: [file('a', '1'), file('b', '1'), file('c', '1', 'android')], nextPageToken: 'next' }))
      .mockResolvedValueOnce(page({ files: [file('b', '2', 'windows', 'New name'), file('d', '3')] }))
    const pcs = await readPcs('secret-token', id('a'), ask)
    expect(pcs).toEqual([{ id: id('d'), name: 'd' }, { id: id('b'), name: 'New name' }])
    expect(ask).toHaveBeenCalledTimes(2)
    const [first, second] = ask.mock.calls
    expect(first[0]).not.toContain('secret-token')
    expect(first[1]?.headers).toEqual({ Authorization: 'Bearer secret-token' })
    expect(second[0]).toContain('pageToken=next')
    expect(first[1]?.method).toBeUndefined()
  })

  it('cleans names like the native list without splitting characters', () => {
    expect(tidy(`  Office\n\u{7}PC  `)).toBe('OfficePC')
    expect(tidy('ş'.repeat(100))).toHaveLength(32)
    expect(tidy('')).toBe('')
  })

  it('uses a finished error for a token that ended', async () => {
    await expect(readPcs('old', '', () => Promise.resolve(new Response('', { status: 401 })))).rejects.toThrow('ended')
  })

  it('keeps temporary entry behind one pretended function', async () => {
    await expect(enter(id('a'), 123)).resolves.toBeUndefined()
  })
})
