// @vitest-environment node
import { describe, it, expect } from 'vitest'
import { cipher, endpoint, identity, newCode, normalizeCode } from './channel'
import { position } from './video'

describe('attended session', () => {
  it('generates grouped, single-use codes with unambiguous symbols', () => {
    const code = newCode()
    expect(code).toMatch(/^[A-HJ-NP-Z2-9]{16}$/)
    expect(normalizeCode(code.toLowerCase().match(/.{4}/g)!.join(' - '))).toBe(code)
    expect(() => normalizeCode('1234')).toThrow()
    expect(newCode()).not.toBe(code)
  })
  it('keeps public endpoints on TLS and rejects embedded credentials or paths', () => {
    expect(endpoint('https://relay.example.org')).toBe('wss://relay.example.org/v1/session')
    for(const url of ['http://example.org', 'https://login@example.org', 'https://example.org/path', 'file:///x', 'wss://example.org']) {
      expect(() => endpoint(url)).toThrow()
    }
  })
  it('authenticates both directions and rejects altered and replayed frames', async () => {
    const code = newCode()
    const [a,b,c] = await Promise.all([identity(code),identity(code),identity(newCode())])
    expect(a.room).toBe(b.room)
    expect(a.room).not.toBe(c.room)
    const [one,two,wrong] = await Promise.all([cipher(a,b.publicKey,'host'),cipher(b,a.publicKey,'join'),cipher(c,a.publicKey,'join')])
    expect(one.check).toBe(two.check)
    const bytes = new Uint8Array([1,2,3])
    const frame = new Uint8Array(await one.encrypt(bytes))
    await expect(two.decrypt(frame)).resolves.toEqual(bytes)
    await expect(wrong.decrypt(frame)).rejects.toThrow()
    await expect(two.decrypt(frame)).rejects.toThrow()
    const result = new Uint8Array(await two.encrypt(bytes))
    result[3] ^= 1
    await expect(one.decrypt(result)).rejects.toThrow()
    await expect(cipher(a,a.publicKey,'join')).rejects.toThrow()
  })
  it('maps actual image coordinates and discards surrounding space', () => {
    const r = {left:10, top:20, width:100, height:200}
    expect(position(r,10,20)).toEqual({x:0,y:0})
    expect(position(r,110,220)).toEqual({x:65535,y:65535})
    expect(position(r,60,120)).toEqual({x:32768,y:32768})
    expect(position(r,9,25)).toBeNull()
  })
})
