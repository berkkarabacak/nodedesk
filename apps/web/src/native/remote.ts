import { Entry, type Leave } from '../entry'
import { googleDrive, type GoogleDrive } from '../signin/google'
import type {
  Board, Choices, Device, Folder, OtherPc, Post, RemoteEvent, ToHost, ToViewer, Want,
} from '@desktop/lib/remote'
import { Film } from './film'
import type { WebLink } from './link'
import { makeWebLink } from './wasm'

export const WEBSITE = 'https://berkkarabacak.github.io/nodedesk/'
export const PRIVACY = WEBSITE + 'privacy.html'

export type Environment = {
  make: () => Promise<WebLink>
  until: () => number
  enter: (id: string, until: number) => Promise<Leave>
}

let deadline = 0
const browserEntry = new Entry(googleDrive)
const live: Environment = { make: makeWebLink, until: () => deadline, enter: (id, until) => browserEntry.enter(id, until) }
const connections = new Set<{ end: (keepalive: boolean) => void }>()

export function setEntryDrive(drive: GoogleDrive) {
  browserEntry.use(drive)
}

export function setEntryUntil(until: number, token = '') {
  deadline = until
  browserEntry.configure(token, until)
}

/** Ends every link, deletes temporary entries, and frees every key. */
export function endConnections(keepalive = false) {
  for (const connection of [...connections]) connection.end(keepalive)
  connections.clear()
}

const emptyPost: Post = { jobs: [], past: [], older: [] }
const stops = new Set<(post: Post) => void>()
export const files = {
  status: () => Promise.resolve(emptyPost),
  onChange: (tell: (post: Post) => void) => {
    stops.add(tell)
    return Promise.resolve(() => stops.delete(tell))
  },
  hint: () => Promise.resolve(false),
  pick: () => Promise.resolve(),
  send: () => Promise.resolve(),
  open: () => Promise.resolve(),
  cancel: () => Promise.resolve(),
  again: () => Promise.resolve(),
  pause: () => Promise.resolve(),
  anyway: () => Promise.resolve(),
  clear: () => Promise.resolve(),
  quit: () => Promise.resolve(),
  onQuit: () => Promise.resolve(() => {}),
}

export const folders = {
  list: (): Promise<Folder> => Promise.resolve({ items: [], more: false }),
  get: () => Promise.resolve(),
  marked: () => Promise.resolve(),
  send: () => Promise.resolve(),
}

let current: Choices = {
  folder: null, tell: false, lidRead: false, hearRead: false, quality: 'auto', sound: true, keys: true, touchpad: false,
  menu: false, clipboard: true, pcs: {}, together: null, mine: [], windows: false, jumps: {},
}
const choiceListeners = new Set<(choices: Choices) => void>()

export const choices = {
  status: () => Promise.resolve(current),
  onChange(tell: (next: Choices) => void) {
    choiceListeners.add(tell)
    return Promise.resolve(() => choiceListeners.delete(tell))
  },
  change(patch: Partial<Omit<Choices, 'folder' | 'pcs' | 'jumps'>> & { pcs?: Choices['pcs']; jumps?: Record<string, string | null> }) {
    const { jumps, ...rest } = patch
    current = { ...current, ...rest, pcs: { ...current.pcs, ...patch.pcs } }
    if (jumps) {
      const next = { ...current.jumps }
      for (const [to, keys] of Object.entries(jumps)) {
        if (keys === null) delete next[to]
        else next[to] = keys
      }
      current = { ...current, jumps: next }
    }
    choiceListeners.forEach(tell => tell(current))
    return Promise.resolve()
  },
  folder: () => Promise.resolve(),
  together: (together: boolean) => choices.change({ together }),
}

const frontListeners = new Set<(tab: number) => void>()
let frontTab = 0
export const inFront = (tab: number) => {
  frontTab = tab
  frontListeners.forEach(tell => tell(tab))
  return Promise.resolve()
}
export const onFront = (tell: (tab: number) => void) => {
  frontListeners.add(tell)
  return Promise.resolve(() => frontListeners.delete(tell))
}

function textBoard(text: string, here: boolean): Board {
  const letters = [...text]
  return { here, at: Date.now() / 1000, kind: 'text', text: letters.slice(0, 2000).join(''), letters: letters.length }
}

/** What the two sides say about the short way. The viewer does not need to know it. */
type Short = { t: 'film'; answer: string } | { t: 'direct' } | { t: 'alive' } | { t: 'ground' }

/** Only capabilities that work in a browser reach the shared viewer. */
function visible(message: ToViewer): ToViewer | null {
  if (message.t === 'welcome') {
    return { ...message, files: false, door: false, copied: false, marked: false, microphone: false, cable: false, check: false }
  }
  if (['files', 'helper', 'helperLine', 'microphone', 'cable', 'devices', 'levels'].includes(message.t)) return null
  return message
}

export function pcIn(tab: number, environment: Environment = live) {
  let link: WebLink | null = null
  let ready: Promise<void> | null = null
  let chain: Promise<void> = Promise.resolve()
  let serial = 0
  let board: Board | null = null
  let events: ((event: RemoteEvent) => void) | null = null
  let leaveEntry: Leave | null = null
  let film: Film | null = null
  let ending: boolean | null = null

  function later(work: () => void): Promise<void> {
    if (!ready) return Promise.reject(new Error('This PC is not connected.'))
    const answer = chain.catch(() => {}).then(() => ready).then(work)
    chain = answer.catch(() => {})
    return answer
  }

  const copied = (event: ClipboardEvent) => {
    if (frontTab !== tab || !current.clipboard) return
    const text = event.clipboardData?.getData('text/plain') || window.getSelection()?.toString() || ''
    if (!text || (board && !board.here && board.kind === 'text' && board.text === text)) return
    board = textBoard(text, true)
    events?.({ e: 'board' })
    void send({ t: 'clipboard', text })
  }

  function onMessage(text: string, tell: (event: RemoteEvent) => void) {
    const parsed = JSON.parse(text) as ToViewer | Short
    if (parsed.t === 'film') return film?.answered(parsed.answer)
    if (parsed.t === 'direct') {
      film?.direct()
      return tell({ e: 'stats', fps: 0, ms: 0, direct: true, kbps: 0 })
    }
    if (parsed.t === 'alive' || parsed.t === 'ground') return
    if (parsed.t === 'welcome' && 'film' in parsed && parsed.film) begin(tell)
    if (parsed.t === 'clipboard') board = textBoard(parsed.text, false)
    const message = visible(parsed)
    if (message) tell({ e: 'message', message })
    if (parsed.t === 'clipboard') tell({ e: 'board' })
  }

  /** Looks for a short way to the PC. Until there is one, or if there is none, everything goes on as before. */
  function begin(tell: (event: RemoteEvent) => void) {
    const made = link
    if (!made || film || !('RTCPeerConnection' in window)) return
    film = new Film({
      say: json => made.send(json),
      dated: json => made.dated(json),
      heard: text => onMessage(text, tell),
      show: video => tell({ e: 'film', film: video }),
      gone() {
        connection.end()
        tell({ e: 'link', state: 'ended', why: 'unreachable' })
      },
    })
  }

  const send = (message: ToHost) => {
    if (['choose', 'cable', 'check', 'helper', 'fetch', 'file', 'paste'].includes(message.t)) return Promise.resolve()
    const text = JSON.stringify(message)
    return later(() => { if (!film?.send(text)) link?.send(text) })
  }
  const connection: OtherPc & { end: (keepalive?: boolean) => void } = {
    connect(id: string, want: Want, onEvent: (event: RemoteEvent) => void, onMedia: (record: ArrayBuffer) => void) {
      const own = ++serial
      ending = null
      events = onEvent
      ready = (async () => {
        const made = await environment.make()
        if (own !== serial) {
          made.close()
          made.free()
          return
        }
        link = made
        connections.add(connection)
        const leave = await environment.enter(made.id(), environment.until())
        if (own !== serial) {
          await leave(ending ?? false).catch(() => {})
          return
        }
        leaveEntry = leave
        made.listen(
          text => { if (own === serial) onMessage(text, onEvent) },
          bytes => { if (own === serial) onMedia(Uint8Array.from(bytes).buffer) },
          text => {
            if (own !== serial) return
            const event = JSON.parse(text) as RemoteEvent
            onEvent(event)
            if (event.e === 'link' && event.state === 'connected') {
              onEvent({ e: 'stats', fps: 0, ms: 0, direct: false, kbps: 0, detour: 'other' })
            }
          },
        )
        made.connect(id)
        made.send(JSON.stringify({
          t: 'hello', version: 1, name: 'Browser', platform: 'browser', ...want, files: false, copied: false, pastes: false, mends: true,
        }))
        document.addEventListener('copy', copied)
      })()
      return ready
    },
    send,
    shown(id: number) { return later(() => link?.shown(id)) },
    take() { return Promise.resolve(false) },
    out: () => Promise.resolve(false),
    hand: () => Promise.resolve(),
    disconnect() {
      connection.end()
      return Promise.resolve()
    },
    end(keepalive = false) {
      ending = ending === true || keepalive
      serial++
      ready = null
      events = null
      document.removeEventListener('copy', copied)
      connections.delete(connection)
      film?.close()
      film = null
      const old = link
      link = null
      old?.close()
      old?.free()
      const leave = leaveEntry
      leaveEntry = null
      if (leave) void leave(keepalive).catch(() => {})
    },
    pick: () => Promise.resolve(),
    give: () => Promise.resolve(),
    save: () => Promise.resolve(),
    stop: () => Promise.resolve(),
    speak: () => Promise.resolve(),
    say: () => Promise.resolve(false),
    async board(): Promise<Board | null> {
      if (!current.clipboard) return null
      if (board) return board
      const text = await navigator.clipboard?.readText().catch(() => '')
      return text ? textBoard(text, true) : null
    },
    keep(picture: ArrayBuffer, now: Date) {
      const two = (value: number) => String(value).padStart(2, '0')
      const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()].map(two).join('-')
      const time = [now.getHours(), now.getMinutes(), now.getSeconds()].map(two).join('.')
      const name = `NodeDesk ${date} ${time}.png`
      const address = URL.createObjectURL(new Blob([picture], { type: 'image/png' }))
      const anchor = document.createElement('a')
      anchor.href = address
      anchor.download = name
      anchor.click()
      setTimeout(() => URL.revokeObjectURL(address), 1000)
      return Promise.resolve(name)
    },
  }
  return connection
}

export const sentence = (error: unknown) =>
  typeof error === 'string' && error ? error : 'That did not work. Try again in a moment.'

export type { Device, OtherPc }
