import type { View as Look } from './choices'
import { chosen, onChoice, type Kind } from './devices'
import { fit, place, type Size } from './geometry'
import { hands, type Around } from './hands'
import { read } from './media'
import { Pictures } from './pictures'
import { Pointer } from './pointer'
import {
  sentence, type CableState, type Display, type Files, type HelperLine, type HelperState, type Job, type Link, type Offer, type OtherPc,
  type RemoteEvent, type Shape, type ScreenState, type SoundDevice, type ToHost,
} from './remote'
import { Sound } from './sound'
import { Pace, type Speed } from './speed'
import type { Road } from './words'
import { lay, moved, pull, sees, type Zoom } from './zoom'

/** The window must keep its size for so long before the other PC is asked for pictures of that size. */
const SETTLE = 400
/** A pointer that a finger moves keeps so far away from the edge of an enlarged picture. */
const MARGIN = 60

/** The parts of the page that a connection works with. */
export type Parts = {
  /** The room for the picture. */
  room: HTMLElement
  /** Exactly as large as the picture. */
  frame: HTMLElement
  canvas: HTMLCanvasElement
  /** Lies over the picture and takes what the person does. */
  field: HTMLTextAreaElement
  /** The pointer, for when it moves by itself. */
  arrow: HTMLImageElement
}

export type News =
  | Exclude<RemoteEvent, { e: 'stats' | 'film' }> | { e: 'speed'; speed: Speed } | { e: 'road'; road: Road } | { e: 'seen' } | { e: 'failed'; sentence: string }
  /** The person saves the files that the other PC offers. */
  | { e: 'taken' }
  /** The person wants the screens there to be black, or not any more. */
  | { e: 'dark'; on: boolean }
  /** The person wants the programs there to hear the microphone here, or not any more. */
  | { e: 'talk'; on: boolean }
  /** The person has read it. */
  | { e: 'dismissed'; what: 'offer' | Job }

/** What one page tells the next that goes on with its connection. */
export type Known = { view: View; shape: Shape | null }

/** What the page needs to know about the connection. */
export type View = {
  link: Link
  /** The other PC is probably asleep, and somebody is asked to wake it. Afterwards: that did not help. */
  waking: boolean
  screen: ScreenState
  displays: Display[]
  display: number
  /** There is a picture. */
  seen: boolean
  speed: Speed
  road: Road
  /** The connection could not even begin. */
  failed: string | null
  /** The connection goes on in another window. */
  out: boolean
  /** The other PC knows what to do with files. */
  files: boolean
  /** It also takes them without an open screen. */
  door: boolean
  /** It sends what is marked there when somebody asks. */
  marks: boolean
  /** It can turn its loudspeakers off. */
  quiet: boolean
  /** It can make its screens black. */
  dims: boolean
  /** Whether they are black. `asked`: it has not answered yet. */
  dark: 'off' | 'asked' | 'on'
  /** They are not black, although the person wants that, and `was` says whether they were. A new one each time. */
  lit: { was: boolean } | null
  /** It says which loudspeakers and microphones it has and how loud they are. */
  check: boolean
  /** Null until it has said so. */
  devices: Record<Kind, SoundDevice[]> | null
  /** Its programs can hear the microphone here. */
  hears: boolean
  /** They could, if it gets a virtual microphone, and how far that is. */
  cable: boolean
  cabling: CableState | null
  /** The person wants that. */
  talks: boolean
  /** They did not hear it, although the person wanted that. A new one each time. */
  unheard: object | null
  /** So often something was copied on one of the two PCs. */
  boards: number
  offer: Offer | null
  /** The files of the offer are on their way, so there is nothing to ask. */
  taken: boolean
  jobs: Partial<Record<Job, Files>>
  /** What the person did last did not arrive. A new one each time that happens. */
  admin: { all?: boolean } | null
  /** What is copied on one of the two PCs can be pasted on the other one, as far as that one is concerned. */
  shares: boolean
  /** Null if the other PC has none. */
  helper: { state: HelperState; lines: HelperLine[] } | null
}

export const beginning: View = {
  link: { state: 'connecting' }, waking: false, screen: 'shown', displays: [], display: 0, seen: false, speed: 'good', road: null, failed: null, out: false,
  files: false, door: false, marks: false, quiet: false, dims: false, dark: 'off', lit: null,
  check: false, devices: null, hears: false, cable: false, cabling: null, talks: true, unheard: null, boards: 0, offer: null, taken: false, jobs: {}, admin: null, shares: true, helper: null,
}

export function follow(view: View, news: News): View {
  switch (news.e) {
    case 'link':
      // What the other PC offered is over with the connection.
      if (news.state !== 'connected') return { ...view, link: news, waking: view.waking && news.state === 'ended', offer: null, shares: true, dark: view.dark === 'on' ? 'asked' : view.dark }
      // It tells again what was said.
      return { ...view, link: news, waking: false, helper: view.helper && { ...view.helper, lines: [] } }
    case 'waking':
      return { ...view, waking: view.link.state === 'connecting' }
    case 'seen':
      return { ...view, seen: true }
    case 'speed':
      return { ...view, speed: news.speed }
    case 'road':
      return { ...view, road: news.road }
    case 'failed':
      return { ...view, failed: news.sentence }
    case 'files': {
      const jobs = { ...view.jobs, [news.job]: news }
      if (news.state === 'failed' && news.why === 'cancelled') delete jobs[news.job]
      if (news.job === 'send' || news.state === 'moving') return { ...view, jobs }
      // What was not saved can be saved again, unless it is not the same any more.
      const over = news.state === 'done' || news.why === 'gone' || news.why === 'changed'
      return { ...view, jobs, taken: false, offer: view.taken && over ? null : view.offer }
    }
    case 'out':
      return { ...view, out: true }
    case 'in':
      // This page has no picture yet.
      return { ...news.known.view, out: false, seen: false }
    case 'talk':
      return { ...view, talks: news.on }
    case 'board':
      return { ...view, boards: view.boards + 1 }
    case 'dark':
      return { ...view, dark: news.on ? 'asked' : 'off' }
    case 'taken':
      return { ...view, taken: true }
    case 'dismissed':
      return news.what === 'offer' ? { ...view, offer: null } : { ...view, jobs: { ...view.jobs, [news.what]: undefined } }
    case 'message': {
      const { message } = news
      if (message.t === 'files') return { ...view, taken: false, offer: message.files.length || message.folders ? message : null }
      if (message.t === 'screen') return { ...view, screen: message.state }
      if (message.t === 'dark') {
        if (view.dark === 'off') return view
        return message.on ? { ...view, dark: 'on' } : { ...view, dark: 'off', lit: { was: view.dark === 'on' } }
      }
      if (message.t === 'devices') return { ...view, devices: { speaker: message.speakers, microphone: message.microphones } }
      if (message.t === 'cable') return { ...view, cabling: message.state, hears: view.hears || message.state === 'ready' }
      if (message.t === 'microphone') return message.on || !view.talks ? view : { ...view, talks: false, unheard: {} }
      if (message.t === 'admin') return { ...view, admin: message }
      if (message.t === 'share') return { ...view, shares: message.on }
      if (message.t === 'helper') return { ...view, helper: { lines: [], ...view.helper, state: message.state } }
      if (message.t === 'helperLine') {
        const lines = [...(message.first || !view.helper ? [] : view.helper.lines), message]
        return { ...view, helper: { state: 'ready', ...view.helper, lines } }
      }
      if (!('displays' in message)) return view
      const { displays, display } = message
      if (message.t !== 'welcome') return { ...view, displays, display }
      const { files = false, door = false, quiet = false, dark: dims = false, check = false, microphone: hears = false, cable = false, marked: marks = false } = message
      return { ...view, displays, display, files, door, marks, quiet, dims, check, hears, cable, cabling: null }
    }
    default:
      return view
  }
}

/** The size of an element in pixels of the screen. */
function pixels(element: HTMLElement): Size {
  const { width, height } = element.getBoundingClientRect()
  return { width: Math.round(width * devicePixelRatio), height: Math.round(height * devicePixelRatio) }
}

type Wishes = Pick<Around, 'whole' | 'touchpad'> & {
  /** How the person wants to see and hear this PC. The first picture is so already. */
  look: Look
  /** Another window has let go of this connection, and it goes on here. */
  handed: boolean
  /** Then there was nothing to go on with. */
  onLost: () => void
}

/** Connects to a PC, shows it and passes on what the person does. */
export function open(otherPc: OtherPc, id: string, parts: Parts, { whole, touchpad, look, handed, onLost }: Wishes, tell: (news: News) => void) {
  const { room, frame, canvas, field, arrow } = parts
  const send = (message: ToHost) => void otherPc.send(message).catch(() => {})
  const sound = new Sound()
  const speaker = () => sound.use(chosen('speaker'))
  const deafen = onChoice(speaker)
  speaker()
  /** As the other PC said it last. */
  let loud: Record<Kind, number> = { speaker: 0, microphone: 0 }
  const pointer = new Pointer(field, arrow)
  const pictures = new Pictures(canvas, {
    shown: picture => void otherPc.shown(picture).catch(() => {}),
    needKey: () => send({ t: 'needKey' }),
    resized() {
      layout()
      tell({ e: 'seen' })
    },
  })

  let display: Display | undefined
  let begun = false
  let over = false
  /** Another window goes on with it. */
  let given = false
  let shape: Shape | null = null
  let area = pixels(room)
  let asked = area
  let zoom: Zoom = 'fit'
  let eye = { x: 0.5, y: 0.5 }

  /** As large as the picture is shown. Null if it is as large as it fits. */
  function enlarged(): Size | null {
    if (zoom === 'fit' || !display) return null
    return { width: Math.round(display.width * Number(zoom)), height: Math.round(display.height * Number(zoom)) }
  }

  function layout() {
    if (!canvas.width) return
    const large = enlarged()
    const at = large ? lay(large, area, eye) : place(canvas, area)
    for (const side of ['left', 'top', 'width', 'height'] as const) frame.style[side] = `${at[side] / devicePixelRatio}px`
    if (display) pointer.look(null, at.width / display.width)
  }

  /** Asks for another size, but only if the pictures would really change. */
  function ask() {
    const wanted = (size: Size) => JSON.stringify(display ? fit(display, size) : size)
    const size = enlarged() ?? area
    if (wanted(size) === wanted(asked)) return
    asked = size
    send({ t: 'size', ...size })
  }

  /** Looks somewhere else in a picture that is larger than its room. */
  function turn(next: typeof eye) {
    if (next.x === eye.x && next.y === eye.y) return
    eye = next
    layout()
    hand.again()
  }

  /** The mouse is near an edge of the room, and the picture moves until it is not or until there is nothing more. */
  let going = 0
  let way = { x: 0, y: 0 }
  let last = 0
  function go(now: number) {
    const large = enlarged()
    going = large && (way.x || way.y) ? requestAnimationFrame(go) : 0
    if (!large || !going) return
    // After a pause of the window it does not jump.
    const part = (Math.min(now - last, 50) / 1000) * devicePixelRatio
    last = now
    turn(moved(eye, { x: way.x * part, y: way.y * part }, large, area))
  }
  function near(event: PointerEvent) {
    way = event.type === 'pointermove' && enlarged() ? pull(event.clientX, event.clientY, room.getBoundingClientRect()) : { x: 0, y: 0 }
    if (going || !(way.x || way.y)) return
    last = performance.now()
    going = requestAnimationFrame(go)
  }
  field.addEventListener('pointermove', near)
  field.addEventListener('pointerleave', near)

  let settling = 0
  const observer = new ResizeObserver(() => {
    area = pixels(room)
    layout()
    clearTimeout(settling)
    settling = window.setTimeout(ask, SETTLE)
  })
  // This box also changes when the window moves to a screen with another scaling.
  observer.observe(room, { box: 'device-pixel-content-box' })

  const hand = hands(field, () => frame.getBoundingClientRect(), (input, afar) => {
    if (input.k === 'move') pointer.sent({ x: input.x, y: input.y }, afar)
    const large = afar && input.k === 'move' && enlarged()
    if (large) turn(sees(eye, { x: input.x / 65535, y: input.y / 65535 }, large, area, MARGIN * devicePixelRatio))
    send({ t: 'input', event: input })
  }, { whole, touchpad, pointer: () => pointer.place, density: () => (display && frame.clientWidth ? display.width / frame.clientWidth : 1) })

  const pace = new Pace()
  let speed: Speed = 'good'
  function quick(now: Speed) {
    if (now !== speed) tell({ e: 'speed', speed: speed = now })
  }

  let road: Road = null
  function goes(now: Road) {
    if (now !== road) tell({ e: 'road', road: road = now })
  }

  /** The page of another window has shown it until now. */
  function goOn({ view, shape: before }: Known) {
    begun = true
    display = view.displays.find(one => one.id === view.display)
    if (before) pointer.look(shape = before, 1)
    speed = view.speed
    road = view.road
  }

  function onEvent(event: RemoteEvent) {
    if (event.e === 'in' && !over) goOn(event.known)
    if (event.e === 'out' && !over) {
      hand.letGo()
      given = true
    }
    // The last word of an earlier connection can still arrive here.
    begun ||= event.e === 'link' && event.state === 'connecting'
    if (over || !begun) return
    // Without a connection, nobody there would hear that something was lifted.
    if (event.e === 'link' && (event.state === 'reconnecting' || event.state === 'ended')) hand.letGo()
    if (event.e === 'film') return pictures.film(event.film)
    if (event.e === 'stats') {
      goes(event.direct ? 'direct' : event.detour ?? null)
      return quick(pace.add(event.ms))
    }
    if (event.e === 'link') {
      pace.forget()
      quick('good')
      goes(null)
    }
    if (event.e !== 'message') return tell(event)
    const { message } = event
    if (message.t === 'cursor') return pointer.moved(message)
    if (message.t === 'levels') return void (loud = message)
    if (message.t === 'cursorShape') return pointer.look(shape = message, display ? frame.clientWidth * devicePixelRatio / display.width : 1)
    if ('displays' in message) {
      display = message.displays.find(one => one.id === message.display)
      layout()
      ask()
    }
    tell(event)
  }

  function onMedia(record: ArrayBuffer) {
    const media = over ? null : read(record)
    if (media?.kind === 'picture') pictures.take(media)
    else if (media?.kind === 'sound') sound.packet(media)
    else if (media?.kind === 'format') sound.format(media.format)
    else if (media?.kind === 'restart') pictures.restart()
  }

  const bad = (error: unknown) => over || tell({ e: 'failed', sentence: sentence(error) })
  if (handed) {
    otherPc.take(onEvent, onMedia).then(there => there || over || onLost(), bad)
    // The window before had another size, and it has sent the PC to sleep.
    send({ t: 'size', ...area })
    send({ t: 'sound', on: look.sound })
    send({ t: 'pause', on: false })
    send({ t: 'needKey' })
  } else otherPc.connect(id, { ...area, fps: 60, sound: look.sound }, onEvent, onMedia).catch(bad)
  // The native half keeps this for the connection that it is making.
  if (look.quality !== 'auto' || handed) send({ t: 'quality', level: look.quality })
  if (look.silent || handed) send({ t: 'quiet', on: !!look.silent })

  return {
    send,
    /** The person wants to see or hear it in another way. */
    look(next: Look) {
      if (next.quality !== look.quality) send({ t: 'quality', level: next.quality })
      if (!next.silent !== !look.silent) send({ t: 'quiet', on: !!next.silent })
      if (next.sound !== look.sound) {
        if (!next.sound) sound.close()
        send({ t: 'sound', on: next.sound })
      }
      look = next
    },
    /** How loud something is now, from 0 to 100. The microphone here is not a part of this. */
    level: (place: 'here' | 'there', kind: Kind) => (place === 'there' ? loud[kind] : sound.level()),
    zoom(next: Zoom) {
      zoom = next
      layout()
      ask()
    },
    /** Another window goes on with it now. Only after `out`. */
    hand: (view: View, pulled: boolean) => otherPc.hand({ view: { ...view, out: false }, shape }, pulled),
    /** What is seen now, as PNG. Null if there is nothing. */
    picture: () => new Promise<Blob | null>(done => (canvas.width ? canvas.toBlob(done, 'image/png') : done(null))),
    close() {
      over = true
      deafen()
      hand.end()
      cancelAnimationFrame(going)
      field.removeEventListener('pointermove', near)
      field.removeEventListener('pointerleave', near)
      observer.disconnect()
      clearTimeout(settling)
      pictures.close()
      sound.close()
      if (!given) void otherPc.disconnect().catch(() => {})
    },
  }
}
