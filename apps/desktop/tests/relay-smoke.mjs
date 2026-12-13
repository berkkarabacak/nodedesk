// Run on Node 24 with the ws package. No desktop access or real screen contents.
import assert from 'node:assert/strict'
import WebSocket from 'ws'
import { connect, newCode } from '../src/support/channel.ts'
const address = process.env.NODEDESK_RELAY
assert(address?.startsWith('https://'))
const health = await fetch(address + '/v1/health', { signal: AbortSignal.timeout(12000), redirect: 'error' })
assert.equal(health.status, 200)
assert.equal((await health.text()).trim(), 'NodeDesk relay v1')
console.log('Relay health verified')
globalThis.window = globalThis
globalThis.WebSocket = class extends WebSocket {
  constructor(url) { super(url, { origin: 'http://tauri.localhost', perMessageDeflate: false }) }
}
const code = newCode()
const sample = crypto.getRandomValues(new Uint8Array(60000))
const deadline = setTimeout(() => { throw Error('Session timed out') }, 45000)
const waiting = Promise.withResolvers()
const hostReady = Promise.withResolvers(), joinReady = Promise.withResolvers()
const ack = Promise.withResolvers(), end = Promise.withResolvers()
const used = Promise.withResolvers()
const fail = msg => { throw Error(String(msg)) }
let received = 0, done = false
const base = { address, code, waiting: fail, frame: fail, message: fail, closed: fail }
const host = connect({ ...base, role: 'host', waiting: waiting.resolve, ready: hostReady.resolve,
  message: async msg => {
    if (msg.kind === 'alive') return
    assert.equal(msg.kind, 'ack')
    if (received === 12) ack.resolve()
    else host.frame(sample)
  },
  closed: why => { if (!done) fail(why) },
})
await waiting.promise
const helper = connect({ ...base, role: 'join', ready: joinReady.resolve,
  frame: async (data, key) => {
    assert(key)
    assert.deepEqual(data, sample)
    received++
    helper.json({ kind: 'ack' })
  },
  message: async m => assert.equal(m.kind, 'alive'),
  closed: why => done ? end.resolve() : fail(why),
})
assert.equal(await hostReady.promise, await joinReady.promise)
console.log('Independent clients matched the verification number')
connect({ ...base, role: 'join', ready: fail, closed: used.resolve })
assert.match(await used.promise, /expired, already used/)
console.log('Duplicate invitation rejected')
host.frame(sample)
await ack.promise
console.log('12 encrypted 60 kB synthetic frames and acknowledgements verified')
done = true
host.close()
await end.promise
clearTimeout(deadline)
console.log('Peer disconnected')
