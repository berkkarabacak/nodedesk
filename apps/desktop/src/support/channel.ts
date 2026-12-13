/// <reference types="vite/client" />
// Rendezvous knows a single-use lookup value, not the invitation or session keys.
// Each side contributes an ephemeral P-256 key. Authenticate the exchange with
// the shared invitation, then use separate AES-GCM keys and ordered counters.
export type Role = 'host' | 'join'
type Bytes = Uint8Array<ArrayBuffer>
const enc = new TextEncoder()
const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
const descriptor = 'https://berkkarabacak.github.io/nodedesk/relay.json'

export function newCode() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), b => alphabet[b % 32]).join('')
}
export function normalizeCode(text: string) {
  const code = text.toUpperCase().replace(/[\s-]/g, '')
  if (code.length !== 16 || [...code].some(ch => !alphabet.includes(ch))) throw Error('Check the 16 characters in your invitation.')
  return code
}
export function endpoint(value: string): string {
  const url = new URL(value.trim())
  if (url.username || url.password || url.search || url.hash || url.pathname !== '/') throw Error('Enter the base HTTPS address of your relay.')
  if (url.protocol === 'https:') return 'wss://' + url.host + '/v1/session'
  if (import.meta.env.DEV && url.protocol === 'http:' && url.hostname === '127.0.0.1') return 'ws://' + url.host + '/v1/session'
  throw Error('The relay requires HTTPS.')
}
export async function resolveRelay(custom: string): Promise<string> {
  if (custom.trim()) return endpoint(custom)
  let result: Response
  try {
    result = await fetch(descriptor, { cache: 'no-store', credentials: 'omit', redirect: 'error', signal: AbortSignal.timeout(8000) })
  } catch {
    throw Error('Could not reach the NodeDesk relay directory. Check your internet connection or enter a relay address.')
  }
  if (result.ok) {
    const json = await result.json()
    if (json.version === 1 && typeof json.url === 'string' && json.url) return endpoint(json.url)
  }
  throw Error('No default relay is online. Open Relay settings and enter your server’s HTTPS address.')
}
function join(...parts: Bytes[]): Bytes {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
  let pos = 0
  for (const part of parts) { out.set(part, pos); pos += part.length }
  return out
}
function hex(bytes: Bytes) {
  return Array.from(bytes, b => b.toString(16).padStart(2,'0')).join('')
}
function iv(seq: number): Bytes {
  if (seq >= 2 ** 32) throw Error('Session expired.')
  const nonce = new Uint8Array(12)
  new DataView(nonce.buffer).setUint32(8, seq)
  return nonce
}
export async function identity(code: string) {
  const secret = await crypto.subtle.importKey('raw', enc.encode(normalizeCode(code)), 'PBKDF2', false, ['deriveBits'])
  const kdf = new Uint8Array(await crypto.subtle.deriveBits({
    name: 'PBKDF2', hash: 'SHA-256', iterations: 250000, salt: enc.encode('NodeDesk/attended/v1'),
  }, secret, 384))
  const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits'])
  return {
    room: hex(kdf.slice(0,16)),
    secret: kdf.slice(16),
    publicKey: new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey)),
    privateKey: pair.privateKey,
  }
}
export async function cipher(local: Awaited<ReturnType<typeof identity>>, peer: Bytes, role: Role) {
  if (peer.length !== 65 || peer[0] !== 4 || hex(peer) === hex(local.publicKey)) throw Error('Invalid peer key.')
  const remote = await crypto.subtle.importKey('raw', peer, { name: 'ECDH', namedCurve: 'P-256' }, false, [])
  const shared = await crypto.subtle.deriveBits({ name: 'ECDH', public: remote }, local.privateKey, 256)
  const root = await crypto.subtle.importKey('raw', shared, 'HKDF', false, ['deriveBits'])
  const pub = role === 'host' ? [local.publicKey, peer] : [peer, local.publicKey]
  const bits = new Uint8Array(await crypto.subtle.deriveBits({
    name: 'HKDF', hash: 'SHA-256', salt: local.secret, info: join(enc.encode('NodeDesk/session/v1'), ...pub),
  }, root, 544))
  const key = (offset: number, purpose: KeyUsage) =>
    crypto.subtle.importKey('raw', bits.slice(offset, offset + 32), 'AES-GCM', false, [purpose])
  const tx = await key(role === 'host' ? 0 : 32, 'encrypt')
  const rx = await key(role === 'host' ? 32 : 0, 'decrypt')
  let sent = 0, received = 0
  return {
    check: String(new DataView(bits.buffer).getUint32(64) % 1000000).padStart(6, '0'),
    encrypt: (bytes: Bytes) => crypto.subtle.encrypt({ name: 'AES-GCM', iv: iv(sent++) }, tx, bytes),
    decrypt: async (bytes: Bytes) => new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: iv(received++) }, rx, bytes)),
  }
}

export type Control = { kind: 'pointer', x: number, y: number, button: number, action: 'move' | 'down' | 'up' }
  | { kind: 'key', vk: number, down: boolean } | { kind: 'wheel', delta: number } | { kind: 'reset' }
export type Message = { kind: 'allow', control: boolean, codec: 'jpeg' | 'vp8' } | { kind: 'ack' }
  | { kind: 'alive' } | { kind: 'viewOnly' } | Control
type Options = {
  role: Role
  address: string
  code: string
  waiting: () => void
  ready: (check: string, vp8: boolean) => void
  message: (msg: Message) => Promise<void>
  frame: (data: Bytes, keyframe: boolean) => Promise<void>
  closed: (why: string) => void
}
export function connect(opts: Options) {
  let socket: WebSocket | undefined, stopped = false, paired = false, verified = false
  let keys: Awaited<ReturnType<typeof cipher>> | undefined
  let incoming = Promise.resolve(), outgoing = Promise.resolve()
  let queued = 0, pending = 0, last = Date.now(), ping = 0
  let alarm = window.setTimeout(() => close('The relay did not respond. Check the address and try again.'), 15000)
  function close(why = 'Session ended.') {
    if (stopped) return
    stopped = true
    clearTimeout(alarm)
    clearInterval(ping)
    socket?.close()
    keys = undefined
    opts.closed(why)
  }
  function fault() { close('The encrypted session could not be verified. Create a new invitation.') }
  function send(bytes: Bytes) {
    if (stopped || !keys || socket?.readyState !== WebSocket.OPEN) return
    if (++queued > 80 || socket.bufferedAmount > 1200000) return close('Connection too slow. Please try again.')
    outgoing = outgoing.then(async () => {
      if (!keys || stopped) return
      const packet = await keys.encrypt(bytes)
      if (!stopped) socket?.send(packet)
      queued--
    }).catch(fault)
  }
  const json = (m: Message) => send(join(new Uint8Array([0]), enc.encode(JSON.stringify(m))))
  async function start() {
    const [local, url] = await Promise.all([identity(opts.code), resolveRelay(opts.address)])
    if (stopped) return
    const ws = new WebSocket(url)
    socket = ws
    ws.binaryType = 'arraybuffer'
    ws.onopen = () => { if (!stopped) ws.send(opts.role + ':' + local.room) }
    ws.onclose = e => close(e.code === 1008 ? 'Code expired, already used or incorrect. Request a new code.' :
      e.code === 1000 ? 'The other person left or the session expired.' : 'Relay disconnected. Check your network or the relay address.')
    async function process(data: unknown) {
      if (stopped) return
      if (!paired && data === 'waiting' && opts.role === 'host') {
        clearTimeout(alarm)
        alarm = window.setTimeout(() => close('Invitation expired. Create a new code.'), 300000)
        opts.waiting()
        return
      }
      if (!paired && data === 'paired') {
        paired = true
        clearTimeout(alarm)
        alarm = window.setTimeout(() => close('The other computer did not verify the invitation.'), 15000)
        ws.send(local.publicKey)
        return
      }
      if (!paired || !(data instanceof ArrayBuffer) || data.byteLength > 524288) throw Error()
      if (!keys) {
        keys = await cipher(local, new Uint8Array(data), opts.role)
        send(new Uint8Array([3, typeof VideoDecoder === 'function' ? 1 : 0]))
        return
      }
      const plain = await keys.decrypt(new Uint8Array(data))
      if (stopped) return
      last = Date.now()
      if (!verified) {
        if (plain.length !== 2 || plain[0] !== 3) throw Error()
        verified = true
        clearTimeout(alarm)
        ping = window.setInterval(() => {
          if (Date.now() - last > 15000) close('Connection lost.')
          else json({ kind: 'alive' })
        }, 3000)
        opts.ready(keys.check, plain[1] === 1)
      } else if (plain[0] === 0 && plain.length <= 1024) {
        await opts.message(JSON.parse(new TextDecoder().decode(plain.subarray(1))))
      } else if ((plain[0] === 1 || plain[0] === 2) && opts.role === 'join') {
        await opts.frame(plain.subarray(1), plain[0] === 1)
      } else throw Error()
    }
    ws.onmessage = e => {
      if (++pending > 128) return close('Too many queued messages.')
      incoming = incoming.then(() => process(e.data)).then(() => { pending-- }).catch(fault)
    }
  }
  void start().catch(e => close(e instanceof Error ? e.message : 'Connection failed.'))
  return {
    close, json,
    frame: (data: Bytes, key = true) => send(join(new Uint8Array([key ? 1 : 2]), data)),
  }
}
