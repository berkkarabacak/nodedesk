import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { setTimeout as pause } from 'node:timers/promises'

const require = createRequire(import.meta.url)
const { WebLink } = require(process.env.NODEDESK_WEB_MODULE)
const host = process.argv[2]
assert.ok(host)

async function main() {
  const link = new WebLink()
  assert.match(link.id(), /^[0-9a-f]{64}$/)
  await link.open()

  const begun = Date.now()
  const say = text => console.log(((Date.now() - begun) / 1000).toFixed(1), text)
  const states = []
  const messages = []
  const pictures = []
  const sounds = []
  const formats = []
  let restarts = 0
  let failure = null
  const safely = run => {
    try { run() } catch (error) { failure = error }
  }
  link.listen(
    text => safely(() => {
      const message = JSON.parse(text)
      messages.push(message)
      if (message.t === 'welcome') link.send(JSON.stringify({ t: 'needKey' }))
    }),
    bytes => safely(() => {
      const record = Uint8Array.from(bytes)
      const view = new DataView(record.buffer, record.byteOffset, record.byteLength)
      say(`media ${record[0]}, ${record.byteLength} bytes`)
      if (record[0] === 1) {
        const id = view.getUint32(1)
        assert.equal(record.byteLength, 1 + 13 + 20_000)
        assert.equal(record[5], id === 1 ? 1 : 0)
        assert.equal(view.getBigUint64(6), BigInt(100 + id))
        assert.ok(record.subarray(14).every(byte => byte === id))
        pictures.push(id)
        link.shown(id)
      } else if (record[0] === 2) {
        assert.equal(record.byteLength, 1 + 8 + 24)
        const at = Number(view.getBigUint64(1))
        assert.ok(record.subarray(9).every(byte => byte === at))
        sounds.push(at)
        if (sounds.length === 2) link.send(JSON.stringify({ t: 'sound', on: false }))
      } else if (record[0] === 3) {
        formats.push(JSON.parse(new TextDecoder().decode(record.subarray(1))))
      } else if (record[0] === 4) {
        assert.equal(record.byteLength, 1)
        restarts++
      } else {
        throw new Error(`unknown media record ${record[0]}`)
      }
    }),
    text => safely(() => {
      say(text)
      states.push(JSON.parse(text))
    }),
  )
  link.connect(host)
  link.send(JSON.stringify({
    t: 'hello', version: 1, name: 'Browser', platform: 'browser', width: 1920, height: 1080,
    fps: 60, sound: true, mends: true,
  }))

  const until = async ready => {
    for (let n = 0; n < 1200; n++) {
      if (failure) throw failure
      if (ready()) return
      await pause(10)
    }
    throw new Error(`timed out: ${JSON.stringify({ states, messages, pictures, sounds, formats })}`)
  }
  await until(() => states.some(state => state.state === 'connected'))
  await until(() => pictures.length === 2 && sounds.length === 2 && formats.length === 1)
  await until(() => messages.some(message => message.t === 'screen' && message.state === 'shown'))
  await until(() => states.some(state => state.state === 'ended'))

  assert.deepEqual(pictures, [1, 2])
  assert.deepEqual(sounds, [1, 2])
  assert.deepEqual(formats, [{ rate: 48000, channels: 2, config: 'ESE=' }])
  assert.equal(restarts, 1)
  assert.equal(states[0].state, 'connecting')
  assert.equal(states[1].state, 'connected')
  assert.deepEqual(states.at(-1), { e: 'link', state: 'ended', why: 'endedThere' })
  assert.ok(messages.some(message => message.t === 'welcome' && message.name === 'Test PC'))
  link.close()
  link.free()
  console.log(JSON.stringify({ pictures: pictures.length, sounds: sounds.length, formats: formats.length, restarts }))
  console.log('browser test passed')
}

main().then(() => process.exit(0), error => {
  console.error(error)
  process.exit(1)
})
