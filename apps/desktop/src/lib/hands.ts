import { spot } from './geometry'
import { meaning } from './keys'
import type { Input } from './remote'

/** The bit of each button in `buttons` of a pointer event. */
const BUTTONS = [[1, 'left'], [2, 'right'], [4, 'middle']] as const
/** The two buttons on the side of a mouse do the same as the keys for back and forward. */
const SIDE_BUTTONS = [[8, 166], [16, 167]] as const

/**
 * Passes on what the person does with pointer and keyboard. `field` lies over
 * the picture and has the focus, so that Windows writes accents, emoji and
 * other languages into it. `whole` tells if even the Windows key belongs to
 * the other PC. Returns a function that ends it.
 */
export function hands(
  field: HTMLTextAreaElement,
  picture: () => DOMRect,
  send: (input: Input) => void,
  whole: () => boolean,
): () => void {
  let move: Input | null = null
  let turned = { dx: 0, dy: 0 }
  let planned = 0
  let pressed = 0
  let accent = false
  const held = new Map<string, number>()

  /** Sends what has gathered since the last picture of this window. */
  const flush = () => {
    cancelAnimationFrame(planned)
    planned = 0
    if (move) send(move)
    move = null
    const [dx, dy] = [Math.round(turned.dx), Math.round(turned.dy)]
    if (dx || dy) send({ k: 'wheel', dx, dy })
    // A touchpad scrolls in fractions.
    turned = { dx: turned.dx - dx, dy: turned.dy - dy }
  }
  const soon = () => {
    planned ||= requestAnimationFrame(flush)
  }

  const point = (event: PointerEvent) => {
    const at = spot(event.clientX, event.clientY, picture())
    if (!at.inside && !pressed) return
    move = { k: 'move', x: at.x, y: at.y }
    soon()
    // A button that went down somewhere else, such as on the bar above, was not meant for the other PC.
    const buttons = pressed || event.type === 'pointerdown' ? event.buttons : 0
    const changed = pressed ^ buttons
    if (!changed) return
    flush()
    pressed = buttons
    for (const [bit, button] of BUTTONS) if (changed & bit) send({ k: 'button', button, down: !!(pressed & bit) })
    for (const [bit, vk] of SIDE_BUTTONS) if (changed & bit) send({ k: 'key', vk, down: !!(pressed & bit) })
  }

  /** Keys that a program presses often have no place on the keyboard. */
  const place = (event: KeyboardEvent) => event.code || String(event.keyCode)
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
    held.clear()
    pressed = 0
    move = null
    field.value = ''
    send({ k: 'release' })
  }

  const listeners: { [K in keyof HTMLElementEventMap]?: (event: HTMLElementEventMap[K]) => void } = {
    pointerdown(event) {
      field.setPointerCapture(event.pointerId)
      point(event)
    },
    pointermove: point,
    pointerup: point,
    pointercancel: point,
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
      held.set(place(event), what)
      send({ k: 'key', vk: what, down: true })
    },
    keyup(event) {
      event.preventDefault()
      lift(place(event))
    },
    input: event => (event as InputEvent).isComposing || write(),
    compositionend: write,
    blur: letGo,
  }
  const entries = Object.entries(listeners) as [string, EventListener][]
  for (const [name, listener] of entries) field.addEventListener(name, listener, { passive: false })
  return () => {
    cancelAnimationFrame(planned)
    for (const [name, listener] of entries) field.removeEventListener(name, listener)
  }
}
