import { Fingers } from './fingers'
import { spot } from './geometry'
import { meaning } from './keys'
import type { Input } from './remote'

/** The bit of each button in `buttons` of a pointer event. */
const BUTTONS = [[1, 'left'], [2, 'right'], [4, 'middle']] as const
/** The two buttons on the side of a mouse do the same as the keys for back and forward. */
const SIDE_BUTTONS = [[8, 166], [16, 167]] as const

/** What the hands have to know about the other PC and about the choices of the person. */
export type Around = {
  /** Even the Windows key belongs to the other PC. */
  whole: () => boolean
  /** Fingers move the pointer like on a touchpad. Otherwise they press what is below them. */
  touchpad: () => boolean
  /** Where the pointer of the other PC is, from 0 to 65535. */
  pointer: () => { x: number; y: number }
  /** So many pixels of the other PC are as wide as one point of this window. */
  density: () => number
}

const touches = ({ pointerType }: PointerEvent) => pointerType === 'touch'
const place = ({ clientX, clientY }: PointerEvent) => ({ x: clientX, y: clientY })

/** So much turns the wheel of Windows for each pixel that something moves: a notch is 120, and usually about 100 pixels. */
const TURN = 1.2
const EDGE = 65535
const within = (value: number) => Math.min(Math.max(value, 0), EDGE)

/**
 * Passes on what the person does with pointer, fingers and keyboard. `field` lies over
 * the picture and has the focus, so that Windows writes accents, emoji and
 * other languages into it. `afar`: a finger moves the pointer without being where it is.
 * `letGo` lifts everything that is down, and `end` does that for the last time. `again` is for a picture that has moved
 * below a mouse that has not.
 */
export function hands(
  field: HTMLTextAreaElement,
  picture: () => DOMRect,
  send: (input: Input, afar?: boolean) => void,
  { whole, touchpad, pointer, density }: Around,
): { letGo: () => void; again: () => void; end: () => void } {
  let move: { x: number; y: number } | null = null
  /** Where the mouse is in this window, as long as it is over the picture. */
  let mouse: { x: number; y: number } | null = null
  /** Where a finger on the touchpad has brought the pointer, also between two pixels. */
  let steered: { x: number; y: number } | null = null
  let turned = { dx: 0, dy: 0 }
  let planned = 0
  let pressed = 0
  let accent = false
  const held = new Map<string, number>()

  /** Sends what has gathered since the last picture of this window. */
  const flush = () => {
    cancelAnimationFrame(planned)
    planned = 0
    if (move) send({ k: 'move', x: Math.round(move.x), y: Math.round(move.y) }, !!steered)
    move = null
    const [dx, dy] = [Math.round(turned.dx), Math.round(turned.dy)]
    if (dx || dy) send({ k: 'wheel', dx, dy })
    // A touchpad scrolls in fractions.
    turned = { dx: turned.dx - dx, dy: turned.dy - dy }
  }
  const soon = () => {
    planned ||= requestAnimationFrame(flush)
  }

  const button = (button: 'left' | 'right' | 'middle', down: boolean) => {
    flush()
    send({ k: 'button', button, down })
  }

  const fingers = new Fingers({
    at(x, y) {
      steered = null
      move = spot(x, y, picture())
      soon()
    },
    by(dx, dy) {
      const { width, height } = picture()
      const { x, y } = steered ?? pointer()
      move = steered = { x: within(x + (dx / Math.max(width, 1)) * EDGE), y: within(y + (dy / Math.max(height, 1)) * EDGE) }
      soon()
    },
    button,
    scroll(dx, dy) {
      turned.dx -= dx * density() * TURN
      turned.dy += dy * density() * TURN
      soon()
    },
  })

  const point = (event: PointerEvent) => {
    steered = null
    const at = spot(event.clientX, event.clientY, picture())
    mouse = at.inside || pressed ? place(event) : null
    if (!mouse) return
    move = at
    soon()
    // A button that went down somewhere else, such as on the bar above, was not meant for the other PC.
    const buttons = pressed || event.type === 'pointerdown' ? event.buttons : 0
    const changed = pressed ^ buttons
    if (!changed) return
    flush()
    pressed = buttons
    for (const [bit, name] of BUTTONS) if (changed & bit) button(name, !!(pressed & bit))
    for (const [bit, vk] of SIDE_BUTTONS) if (changed & bit) send({ k: 'key', vk, down: !!(pressed & bit) })
  }

  /** Keys that a program presses often have no place on the keyboard. */
  const which = (event: KeyboardEvent) => event.code || String(event.keyCode)
  const lift = (key: string) => {
    const vk = held.get(key)
    if (vk !== undefined && held.delete(key)) send({ k: 'key', vk, down: false })
  }

  const write = () => {
    // Programs write a character like 👋 in two halves.
    if (/[\ud800-\udbff]$/.test(field.value)) return
    if (field.value) send({ k: 'text', text: field.value })
    field.value = ''
  }

  const letGo = () => {
    fingers.cancel()
    held.clear()
    pressed = 0
    move = null
    turned = { dx: 0, dy: 0 }
    field.value = ''
    send({ k: 'release' })
  }

  const listeners: { [K in keyof HTMLElementEventMap]?: (event: HTMLElementEventMap[K]) => void } = {
    pointerdown(event) {
      field.setPointerCapture(event.pointerId)
      if (!touches(event)) return point(event)
      if (event.isPrimary) {
        flush()
        fingers.forget()
        // Somebody else may have moved the pointer meanwhile.
        steered = null
      }
      // Only what has the focus hears that the window loses it.
      field.focus({ preventScroll: true })
      fingers.down(event.pointerId, place(event), event.timeStamp, touchpad())
    },
    pointermove: event => (touches(event) ? fingers.move(event.pointerId, place(event), event.timeStamp) : point(event)),
    pointerup: event => (touches(event) ? fingers.up(event.pointerId, event.timeStamp) : point(event)),
    pointerleave: () => { mouse = null },
    pointercancel: event => (touches(event) ? fingers.gone(event.pointerId) : point(event)),
    // This also comes after a finger or a button was lifted, and then nothing is down any more.
    lostpointercapture: event => (touches(event) ? fingers.gone(event.pointerId) : pressed && letGo()),
    contextmenu: event => event.preventDefault(),
    wheel(event) {
      event.preventDefault()
      // These count like Windows does: 120 is one notch.
      const { wheelDeltaX, wheelDeltaY } = event as WheelEvent & { wheelDeltaX: number; wheelDeltaY: number }
      turned.dx -= wheelDeltaX
      turned.dy += wheelDeltaY
      soon()
    },
    keydown(event) {
      // After an accent key, the space bar writes the accent itself.
      const what = accent && event.key === ' ' ? 'text' : meaning(event, whole())
      accent = event.key === 'Dead'
      // Windows reports AltGr as Ctrl and AltGr.
      if (event.key === 'AltGraph') lift('ControlLeft')
      if (what === 'text') return
      event.preventDefault()
      if (what === null) return
      held.set(which(event), what)
      send({ k: 'key', vk: what, down: true })
    },
    keyup(event) {
      event.preventDefault()
      lift(which(event))
    },
    input: event => (event as InputEvent).isComposing || write(),
    compositionend: write,
    blur: letGo,
  }
  const entries = Object.entries(listeners) as [string, EventListener][]
  for (const [name, listener] of entries) field.addEventListener(name, listener, { passive: false })
  return {
    letGo,
    again() {
      if (!mouse) return
      move = spot(mouse.x, mouse.y, picture())
      soon()
    },
    end() {
      for (const [name, listener] of entries) field.removeEventListener(name, listener)
      letGo()
      cancelAnimationFrame(planned)
    },
  }
}
