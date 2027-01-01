import { describe, expect, it, vi } from 'vitest'
import { readPcs, tidy } from './list'
import type { GoogleDrive } from './signin/google'

const id = (letter: string) => letter.repeat(64)
const file = (letter: string, modifiedTime: string, platform = 'windows', name = letter) => ({
  id: `file-${letter}-${modifiedTime}`,
  modifiedTime,
  properties: { id: id(letter), name, platform },
})

function drive(list: GoogleDrive['list']): GoogleDrive {
  return { list, create: vi.fn(), remove: vi.fn() }
}

describe('read-only device list', () => {
  it('reads every page, shows only PCs, and takes the newest entry once', async () => {
    const list = vi.fn<GoogleDrive['list']>()
      .mockResolvedValueOnce({ files: [file('a', '1'), file('b', '1'), file('c', '1', 'android')], nextPageToken: 'next' })
      .mockResolvedValueOnce({ files: [file('b', '2', 'windows', 'New name'), file('d', '3')] })
    const google = drive(list)
    const pcs = await readPcs('secret-token', id('a'), google)
    expect(pcs).toEqual([{ id: id('d'), name: 'd' }, { id: id('b'), name: 'New name' }])
    expect(list).toHaveBeenCalledTimes(2)
    expect(list).toHaveBeenNthCalledWith(1, 'secret-token', '')
    expect(list).toHaveBeenNthCalledWith(2, 'secret-token', 'next')
    expect(google.create).not.toHaveBeenCalled()
    expect(google.remove).not.toHaveBeenCalled()
  })

  it('cleans names like the native list without splitting characters', () => {
    expect(tidy(`  Office\n\u{7}PC  `)).toBe('OfficePC')
    expect(tidy('ş'.repeat(100))).toHaveLength(32)
    expect(tidy('')).toBe('')
  })

  it('uses a finished error for a token that ended', async () => {
    const google = drive(() => Promise.reject(new Error('ended')))
    await expect(readPcs('old', '', google)).rejects.toThrow('ended')
  })
})
