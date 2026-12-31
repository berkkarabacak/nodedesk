// The other PC of the pretended native half: a drawn desktop, encoded like a real one.

import type { Channel } from '@tauri-apps/api/core'
import { fit, type Size } from '../lib/geometry'
import type { Board, Display, Files, HelperLine, HelperState, Input, Job, Order, RemoteEvent, ScreenState, ToViewer, Trouble, Want, Why } from '../lib/remote'
import type { Other } from './pretend'

const displays: Display[] = [
  { id: 1, name: 'Screen 1', width: 1680, height: 1050, primary: true },
  { id: 2, name: 'Screen 2', width: 1920, height: 1080, primary: false },
]

type Scene = { screen: Size & { id: number }; text: string; at: { x: number; y: number }; pressed: boolean }

function draw(paper: OffscreenCanvasRenderingContext2D, { screen: { width, height, id }, text, at, pressed }: Scene) {
  const sky = paper.createLinearGradient(0, 0, width, height)
  sky.addColorStop(0, id === 1 ? '#0f3d5c' : '#3b1d5c')
  sky.addColorStop(1, id === 1 ? '#1b7a6e' : '#a3485f')
  paper.fillStyle = sky
  paper.fillRect(0, 0, width, height)
  paper.fillStyle = '#10151cd9'
  paper.fillRect(0, height - 48, width, 48)
  paper.fillStyle = '#f8fafc'
  paper.font = '15px Segoe UI'
  paper.fillText(new Date().toLocaleTimeString('en-GB'), width - 90, height - 19)
  paper.fillRect(200, 130, 900, 560)
  paper.fillStyle = '#e2e8f0'
  paper.fillRect(200, 130, 900, 40)
  paper.fillStyle = '#0f172a'
  paper.fillText('Letter.txt', 218, 156)
  paper.font = '18px Segoe UI'
  const lines = `Dear Ada,\n\nthe small text here shows how sharp the picture is.\n${text}|`.split('\n')
  lines.forEach((line, n) => paper.fillText(line, 224, 212 + n * 30))
  if (!pressed) return
  paper.strokeStyle = '#6ee7b7'
  paper.lineWidth = 4
  paper.beginPath()
  paper.arc((at.x / 65535) * width, (at.y / 65535) * height, 24, 0, Math.PI * 2)
  paper.stroke()
}

/** An arrow like the one of Windows. */
function arrow(): ToViewer {
  const paper = new OffscreenCanvas(32, 32).getContext('2d')
  if (!paper) throw new Error('No canvas')
  paper.fill(new Path2D('M0 0v21l5-5 4 8 4-2-4-8h7z'))
  paper.fillStyle = '#fff'
  paper.fill(new Path2D('M1 2.5v16l4-4 4.500 8 2-1-4-8h6z'))
  const rgba = btoa(String.fromCharCode(...paper.getImageData(0, 0, 32, 32).data))
  return { t: 'cursorShape', width: 32, height: 32, hotX: 0, hotY: 0, rgba }
}

const copied = [{ name: 'report.pdf', size: 2_100_000 }, { name: 'The minutes of the meeting about the new offices in spring.docx', size: 88_000 }]
const troubles: Trouble[] = ['full', 'gone', 'changed', 'lost', 'failed']

/** A picture that somebody copied: sky, sun and sea, as PNG in base64. */
function scenery(width: number, height: number): string {
  const canvas = Object.assign(document.createElement('canvas'), { width, height })
  const pen = canvas.getContext('2d')
  if (!pen) return ''
  const sky = pen.createLinearGradient(0, 0, 0, height)
  sky.addColorStop(0, '#3b6fb5')
  sky.addColorStop(1, '#f7c987')
  pen.fillStyle = sky
  pen.fillRect(0, 0, width, height)
  pen.fillStyle = '#fff3d0'
  pen.arc(width * 0.7, height * 0.5, height * 0.12, 0, 7)
  pen.fill()
  pen.fillStyle = '#1f5673'
  pen.fillRect(0, height * 0.7, width, height)
  return canvas.toDataURL().split(',')[1]
}

/**
 * `state` is a screen state, a link state, a reason for the end (`ended-off`), `lost` for an end after
 * a while, something about files: `offer`,
 * `offers`, `folder`, `older` for a PC that takes files only through its screen, or why files fail half-way there,
 * `deaf` for one without a virtual microphone, `copied`, `picture`, `kept` or `nothing` for what is on the clipboard,
 * something about the helper: `helper-off`, `helper-works`, `slow` for a slow connection, or `single` for a PC with one screen: ?other=…
 */
export function desktop(state: string, want: Want & { events: Channel<RemoteEvent>; media: Channel<ArrayBuffer> }): Other {
  const { events, media } = want
  const tell = (message: ToViewer) => events.onmessage({ e: 'message', message })
  const scene: Scene = { screen: displays[0], text: '', at: { x: 9000, y: 40000 }, pressed: false }
  const paper = new OffscreenCanvas(1, 1).getContext('2d', { alpha: false })
  let limit: Size = want
  const screens = state === 'single' ? displays.slice(0, 1) : displays
  let encoder: VideoEncoder | undefined
  let [id, waiting, key, paused] = [0, 0, true, false]
  const moving: Partial<Record<Job, ReturnType<typeof setInterval>>> = {}

  /** Files need five seconds. */
  function move(job: Job, cancel: boolean) {
    clearInterval(moving[job])
    const about = { job, name: copied[0].name, nth: 1, count: 1, bytes: 0, size: copied[0].size }
    const say = (files: Files) => events.onmessage({ e: 'files', ...files })
    if (cancel) return say({ ...about, state: 'failed', why: 'cancelled' })
    const why = troubles.find(trouble => trouble === state)
    say({ ...about, state: 'moving' })
    moving[job] = setInterval(() => {
      about.bytes = Math.min(about.size, about.bytes + about.size / 25)
      const end = about.bytes >= about.size * (why ? 0.5 : 1)
      if (end) clearInterval(moving[job])
      say(end && why ? { ...about, state: 'failed', why } : { ...about, state: end ? 'done' : 'moving' })
    }, 200)
  }

  /** The helper needs a second for a step, and it always does the same. */
  const steps: [HelperLine['who'], string][] = [
    ['step', 'Clicks'], ['step', 'Types “Letter.txt”'], ['step', 'Presses Enter'],
    ['helper', 'The letter is open now. Shall I send it to Ada?'], ['step', 'This cost about 4 US cents.'],
  ]
  let doing: ReturnType<typeof setInterval> | undefined
  let [begun, step] = [false, 0]
  const now = (state: HelperState) => tell({ t: 'helper', state })
  const say = (who: HelperLine['who'], text: string) => {
    tell({ t: 'helperLine', who, text, first: !begun })
    begun = true
  }
  function work() {
    clearInterval(doing)
    now('working')
    doing = setInterval(() => {
      say(...steps[step])
      step = (step + 1) % steps.length
      if (step) return
      clearInterval(doing)
      now('ready')
    }, 1500)
  }
  function order(order: Order) {
    if (order.k === 'say') say('person', order.text)
    if (order.k !== 'stop') return work()
    clearInterval(doing)
    step = 0
    now('ready')
  }

  function pack(chunk: EncodedVideoChunk) {
    const record = new Uint8Array(14 + chunk.byteLength)
    const view = new DataView(record.buffer)
    record[0] = 1
    view.setUint32(1, ++id)
    record[5] = chunk.type === 'key' ? 1 : 0
    chunk.copyTo(record.subarray(14))
    waiting++
    media.onmessage(record.buffer)
  }

  function begin() {
    encoder?.close()
    encoder = new VideoEncoder({ output: pack, error: console.error })
    encoder.configure({
      codec: 'avc1.640032', avc: { format: 'annexb' }, latencyMode: 'realtime', bitrate: 12_000_000, framerate: 30,
      ...fit(scene.screen, limit),
    })
    key = true
  }

  function picture() {
    if (!paper || !encoder || encoder.state !== 'configured' || waiting > 2 || paused) return
    const size = fit(scene.screen, limit)
    Object.assign(paper.canvas, size)
    paper.scale(size.width / scene.screen.width, size.height / scene.screen.height)
    draw(paper, scene)
    const frame = new VideoFrame(paper.canvas, { timestamp: performance.now() * 1000 })
    encoder.encode(frame, { keyFrame: key })
    key = false
    frame.close()
  }

  function act(input: Input) {
    if (doing && step && (input.k === 'button' || input.k === 'key' || input.k === 'wheel' || input.k === 'text')) {
      clearInterval(doing)
      now('paused')
    }
    if (input.k === 'move') tell({ t: 'cursor', x: (scene.at.x = input.x), y: (scene.at.y = input.y), shown: true })
    if (input.k === 'button') scene.pressed = input.down
    if (input.k === 'button' && input.down && state === 'admin') tell({ t: 'admin', all: false })
    if (input.k === 'text') scene.text += input.text
    if (input.k === 'key' && input.down) scene.text += input.vk === 32 ? ' ' : input.vk === 13 ? '\n' : ` [${input.vk}] `
  }

  const sound = {
    speakers: [{ id: 'a', name: 'Speakers (Realtek Audio)', used: true }, { id: 'b', name: 'Headphones (Jabra Evolve2 65)', used: false }],
    microphones: [{ id: 'c', name: 'Microphone Array (Realtek Audio)', used: true }, { id: 'd', name: 'Headset (Jabra Evolve2 65)', used: false }],
  }
  let checking: ReturnType<typeof setInterval> | undefined
  let chimed = 0
  function check(on: boolean) {
    clearInterval(checking)
    if (!on) return
    tell({ t: 'devices', ...sound })
    checking = setInterval(() => tell({ t: 'levels', speaker: Date.now() - chimed < 700 ? 80 : 12, microphone: 45 + Math.round(15 * Math.sin(Date.now() / 200)) }), 100)
  }
  const at = Math.floor(Date.now() / 1000) - 70
  const boards: Record<string, () => Board | null> = {
    copied: () => ({
      here: true, at, kind: 'files', count: 25,
      files: [{ name: 'Beach.jpg', size: 3_400_000, folder: false, png: scenery(240, 180) }, { name: 'Spring', size: null, folder: true, png: null }, ...copied.map(file => ({ ...file, folder: false, png: null }))],
    }),
    picture: () => ({ here: false, at, kind: 'picture', png: scenery(760, 428), width: 1920, height: 1080 }),
    kept: () => ({ here: true, at, kind: 'kept' }), nothing: () => null,
  }

  events.onmessage({ e: 'link', state: 'connecting' })
  const why = ['unreachable', 'noInternet', 'removed', 'oldVersion', 'off', 'replaced', 'endedThere'].find(one => 'ended-' + one === state) as Why | undefined
  const timers = [
    setTimeout(() => {
      if (state === 'connecting') return
      if (state === 'waking' || state === 'asleep') events.onmessage({ e: 'waking' })
      if (state === 'waking') return
      if (state === 'asleep') return events.onmessage({ e: 'link', state: 'ended', why: 'unreachable' })
      if (why) return events.onmessage({ e: 'link', state: 'ended', why })
      events.onmessage({ e: 'link', state: 'connected' })
      tell({ t: 'welcome', displays: screens, display: 1, files: true, door: state !== 'older', quiet: state !== 'older', dark: state !== 'older', check: state !== 'older', microphone: state !== 'older' && state !== 'deaf', cable: state === 'deaf', marked: state !== 'older' })
      tell(arrow())
      tell({ t: 'cursor', ...scene.at, shown: true })
      now(state === 'helper-off' ? 'off' : 'ready')
      begin()
    }, 500),
    setInterval(picture, 33),
    setInterval(() => events.onmessage({ e: 'stats', fps: 30, ms: state === 'slow' ? 250 : 20, direct: state !== 'slow', kbps: 4000, ...(state === 'slow' && { detour: 'vpnThere' }) }), 1000),
    setTimeout(() => {
      if (state === 'reconnecting') events.onmessage({ e: 'link', state })
      if (state === 'lost') events.onmessage({ e: 'link', state: 'ended', why: 'unreachable' })
      const count = ['folder', 'offer', 'offers'].indexOf(state)
      if (count >= 0) tell({ t: 'files', offer: 1, files: copied.slice(0, count), folders: state !== 'offer' })
      if (state === 'helper-works') order({ k: 'say', text: 'Open the letter to Ada' })
      if (state === 'locked' || state === 'dark') tell({ t: 'screen', state: (state === 'dark' ? 'off' : state) as ScreenState })
    }, 2000),
  ]

  return {
    take(message) {
      if (message.t === 'needKey') key = true
      if (message.t === 'dark') tell(message)
      if (message.t === 'check') check(message.on)
      if (message.t === 'chime') chimed = Date.now()
      if (message.t === 'cable') setTimeout(() => tell({ t: 'cable', state: 'ready' }), 1500)
      if (message.t === 'choose') {
        const list = message.kind === 'speaker' ? 'speakers' : 'microphones'
        sound[list] = sound[list].map(one => ({ ...one, used: one.id === message.id }))
        tell({ t: 'devices', ...sound })
      }
      if (message.t === 'pause') paused = message.on
      if (message.t === 'input') act(message.event)
      if (message.t === 'helper') order(message.order)
      if (message.t === 'size') limit = message
      if (message.t === 'display') scene.screen = displays.find(one => one.id === message.id) ?? scene.screen
      if (message.t === 'display') tell({ t: 'displays', displays: screens, display: message.id })
      if (message.t === 'size' || message.t === 'display') begin()
    },
    shown: () => void waiting--,
    stop: () => [...timers, doing, checking, ...Object.values(moving)].forEach(clearInterval),
    files: move,
    board: () => (state in boards ? boards[state]() : { here: false, at, kind: 'text', text: 'Dear Ada,\n\nthe minutes of the meeting are in the folder “Spring”. Can you read them before Friday?', letters: 98 }),
  }
}
