import type { View as Look } from './choices'
import { fit, place, type Size } from './geometry'
import { hands, type Around } from './hands'
import { read } from './media'
import { Pictures } from './pictures'
import { Pointer } from './pointer'
import {
  sentence, type Display, type Files, type HelperLine, type HelperState, type Job, type Link, type Offer, type OtherPc,
  type RemoteEvent, type ScreenState, type ToHost,
} from './remote'
import { Sound } from './sound'

/** The window must keep its size for so long before the other PC is asked for pictures of that size. */
const SETTLE = 400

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
  | RemoteEvent | { e: 'seen' } | { e: 'failed'; sentence: string }
  /** The person saves the files that the other PC offers. */
  | { e: 'taken' }
  /** The person has read it. */
  | { e: 'dismissed'; what: 'offer' | Job }

/** What the page needs to know about the connection. */
export type View = {
  link: Link
  screen: ScreenState
  displays: Display[]
  display: number
  /** There is a picture. */
  seen: boolean
  /** The connection could not even begin. */
  failed: string | null
  /** The other PC knows what to do with files. */
  files: boolean
  /** It also takes them without an open screen. */
  door: boolean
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
  link: { state: 'connecting' }, screen: 'shown', displays: [], display: 0, seen: false, failed: null,
  files: false, door: false, offer: null, taken: false, jobs: {}, admin: null, shares: true, helper: null,
}

export function follow(view: View, news: News): View {
  switch (news.e) {
    case 'link':
      // What the other PC offered is over with the connection.
      if (news.state !== 'connected') return { ...view, link: news, offer: null, shares: true }
      // It tells again what was said.
      return { ...view, link: news, helper: view.helper && { ...view.helper, lines: [] } }
    case 'seen':
      return { ...view, seen: true }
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
    case 'taken':
      return { ...view, taken: true }
    case 'dismissed':
      return news.what === 'offer' ? { ...view, offer: null } : { ...view, jobs: { ...view.jobs, [news.what]: undefined } }
    case 'message': {
      const { message } = news
      if (message.t === 'files') return { ...view, taken: false, offer: message.files.length || message.folders ? message : null }
      if (message.t === 'screen') return { ...view, screen: message.state }
      if (message.t === 'admin') return { ...view, admin: message }
      if (message.t === 'share') return { ...view, shares: message.on }
      if (message.t === 'helper') return { ...view, helper: { lines: [], ...view.helper, state: message.state } }
      if (message.t === 'helperLine') {
        const lines = [...(message.first || !view.helper ? [] : view.helper.lines), message]
        return { ...view, helper: { state: 'ready', ...view.helper, lines } }
      }
      if (!('displays' in message)) return view
      const { files, door } = message.t === 'welcome' ? message : view
      return { ...view, displays: message.displays, display: message.display, files: files === true, door: door === true }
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
}

/** Connects to a PC, shows it and passes on what the person does. */
export function open(otherPc: OtherPc, id: string, parts: Parts, { whole, touchpad, look }: Wishes, tell: (news: News) => void) {
  const { room, frame, canvas, field, arrow } = parts
  const send = (message: ToHost) => void otherPc.send(message).catch(() => {})
  const sound = new Sound()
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
  let area = pixels(room)
  let asked = area

  function layout() {
    if (!canvas.width) return
    const at = place(canvas, area)
    for (const side of ['left', 'top', 'width', 'height'] as const) frame.style[side] = `${at[side] / devicePixelRatio}px`
    if (display) pointer.look(null, at.width / display.width)
  }

  /** Asks for another size, but only if the pictures would really change. */
  function ask() {
    const wanted = (size: Size) => JSON.stringify(display ? fit(display, size) : size)
    if (wanted(area) === wanted(asked)) return
    asked = area
    send({ t: 'size', ...area })
  }

  let settling = 0
  const observer = new ResizeObserver(() => {
    area = pixels(room)
    layout()
    clearTimeout(settling)
    settling = window.setTimeout(ask, SETTLE)
  })
  // This box also changes when the window moves to a screen with another scaling.
  observer.observe(room, { box: 'device-pixel-content-box' })

  const { letGo, end } = hands(field, () => frame.getBoundingClientRect(), (input, afar) => {
    if (input.k === 'move') pointer.sent({ x: input.x, y: input.y }, afar)
    send({ t: 'input', event: input })
  }, { whole, touchpad, pointer: () => pointer.place, density: () => (display && frame.clientWidth ? display.width / frame.clientWidth : 1) })

  function onEvent(event: RemoteEvent) {
    // The last word of an earlier connection can still arrive here.
    begun ||= event.e === 'link' && event.state === 'connecting'
    if (over || !begun) return
    // Without a connection, nobody there would hear that something was lifted.
    if (event.e === 'link' && (event.state === 'reconnecting' || event.state === 'ended')) letGo()
    if (event.e !== 'message') return tell(event)
    const { message } = event
    if (message.t === 'cursor') return pointer.moved(message)
    if (message.t === 'cursorShape') return pointer.look(message, display ? frame.clientWidth * devicePixelRatio / display.width : 1)
    if ('displays' in message) {
      display = message.displays.find(one => one.id === message.display)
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

  otherPc.connect(id, { ...area, fps: 60, sound: look.sound }, onEvent, onMedia)
    .catch(error => over || tell({ e: 'failed', sentence: sentence(error) }))
  // The native half keeps this for the connection that it is making.
  if (look.quality !== 'auto') send({ t: 'quality', level: look.quality })

  return {
    send,
    /** The person wants to see or hear it in another way. */
    look(next: Look) {
      if (next.quality !== look.quality) send({ t: 'quality', level: next.quality })
      if (next.sound !== look.sound) {
        if (!next.sound) sound.close()
        send({ t: 'sound', on: next.sound })
      }
      look = next
    },
    close() {
      over = true
      end()
      observer.disconnect()
      clearTimeout(settling)
      pictures.close()
      sound.close()
      void otherPc.disconnect().catch(() => {})
    },
  }
}
