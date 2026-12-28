// What fingers on the touch screen of this PC mean for the other PC. The phone does the same, see docs/one-app.md.

type Place = { x: number; y: number }

/** What the fingers do there. Places and ways are in points of this window. */
export type Does = {
  /** The pointer goes to this place of the window. */
  at(x: number, y: number): void
  /** The pointer goes so far from where it is. */
  by(dx: number, dy: number): void
  button(button: 'left' | 'right', down: boolean): void
  /** What is below the pointer follows the fingers. */
  scroll(dx: number, dy: number): void
}

/** So far a finger slips without wanting to. */
const SLIP = 8
/** The same for one that has rested. */
const PULL = 12
/** Whoever rests so long wants a right-click. */
const HOLD = 500
/** On the touchpad, a finger that lies there longer wants nothing. */
const FORGOTTEN = 1500
/** Two fingers that are lifted so soon want a right-click. */
const TAP = 400
/** On the touchpad the button stays down so long after a tap, because a tap and a drag at once moves things. */
const LINGER = 220
/** A second tap so soon and so near is a double click, and Windows wants both at the same place. */
const TWICE = { time: 500, way: 24 }
/** A quick finger moves the pointer further: at this speed, in points per millisecond, twice as far, and at most so much. */
const BRISK = 0.8
const FURTHEST = 2.5

/**
 * `open`: one finger, and nobody knows yet what it wants. `held`: it has rested. `steer`: it moves the pointer.
 * `pair`: two, and nobody knows yet. `over`: what is still there means nothing until all are lifted.
 */
type State = 'none' | 'open' | 'held' | 'drag' | 'steer' | 'pair' | 'scroll' | 'over'

const way = (a: Place, b: Place) => Math.hypot(a.x - b.x, a.y - b.y)

/** Times are in milliseconds. Whoever ends something early calls `cancel`, so that no button stays down. */
export class Fingers {
  private readonly on = new Map<number, Place & { time: number }>()
  private state: State = 'none'
  private pad = false
  /** The finger that came first, and where and when that was. For two it is the middle between them. */
  private first = 0
  private start = { x: 0, y: 0, time: 0 }
  private last: Place = { x: 0, y: 0 }
  private tapped = { x: 0, y: 0, time: -Infinity }
  private left = false
  private timer: ReturnType<typeof setTimeout> | undefined

  constructor(private readonly does: Does) {}

  /** `pad`: it moves the pointer like on a touchpad. Otherwise it presses what is below it. */
  down(id: number, { x, y }: Place, time: number, pad: boolean) {
    this.on.set(id, { x, y, time })
    if (this.on.size === 1) {
      // On the touchpad the button may still be down from the tap before.
      clearTimeout(this.timer)
      this.state = 'open'
      this.pad = pad
      this.first = id
      this.start = { x, y, time }
      if (!this.left) this.timer = setTimeout(() => this.rested(), HOLD)
    } else if (this.on.size === 2 && ['open', 'held', 'steer'].includes(this.state)) {
      this.lift()
      this.state = 'pair'
      this.last = this.middle()
      this.start = { ...this.last, time }
    } else if (this.state !== 'drag') {
      this.state = 'over'
    }
  }

  move(id: number, { x, y }: Place, time: number) {
    const finger = this.on.get(id)
    if (!finger) return
    const before = { ...finger }
    Object.assign(finger, { x, y, time })
    const { does, start, pad } = this
    switch (this.state) {
      case 'open':
      case 'held':
        if (way(finger, start) <= (this.state === 'held' ? PULL : SLIP)) return
        clearTimeout(this.timer)
        this.state = !pad || this.left ? 'drag' : 'steer'
        if (pad) return
        does.at(start.x, start.y)
        this.press(true)
        return does.at(x, y)
      case 'drag':
      case 'steer': {
        if (id !== this.first) return
        if (!pad) return does.at(x, y)
        const speed = way(finger, before) / Math.max(time - before.time, 1)
        const gain = Math.min(1 + speed / BRISK, FURTHEST)
        return does.by((x - before.x) * gain, (y - before.y) * gain)
      }
      case 'pair':
      case 'scroll': {
        const now = this.middle()
        if (this.state === 'pair') {
          if (way(now, start) <= SLIP) return
          this.state = 'scroll'
          if (!pad) does.at(start.x, start.y)
        } else does.scroll(now.x - this.last.x, now.y - this.last.y)
        this.last = now
      }
    }
  }

  up(id: number, time: number) {
    const { state, does, start, pad } = this
    if (!this.on.delete(id) || (state === 'drag' && id !== this.first)) return
    clearTimeout(this.timer)
    if (state === 'open') this.tap(time)
    if (state === 'drag') this.press(false)
    if ((state === 'held' && !(pad && time - start.time > FORGOTTEN)) || (state === 'pair' && time - start.time <= TAP)) {
      if (!pad) does.at(start.x, start.y)
      does.button('right', true)
      does.button('right', false)
    }
    this.state = this.on.size ? 'over' : 'none'
  }

  /** Windows took this finger away, for example for a movement of its own. */
  gone(id: number) {
    if (this.on.delete(id)) this.cancel()
  }

  /** Nothing stays down, and fingers that are still there mean nothing any more. */
  cancel() {
    this.lift()
    this.state = this.on.size ? 'over' : 'none'
  }

  /** All fingers are gone, also those of which nobody heard that. */
  forget() {
    if (!this.on.size) return
    this.on.clear()
    this.cancel()
  }

  private rested() {
    this.state = 'held'
    // The pointer shows what the right-click is for.
    if (!this.pad) this.does.at(this.start.x, this.start.y)
  }

  private tap(time: number) {
    const { does, start, pad, tapped } = this
    if (pad) {
      this.press(false)
      this.press(true)
      this.timer = setTimeout(() => this.press(false), LINGER)
      return
    }
    const place = time - tapped.time < TWICE.time && way(start, tapped) < TWICE.way ? tapped : start
    this.tapped = { x: place.x, y: place.y, time }
    does.at(place.x, place.y)
    this.press(true)
    this.press(false)
  }

  private lift() {
    clearTimeout(this.timer)
    this.press(false)
  }

  private press(down: boolean) {
    if (down === this.left) return
    this.left = down
    this.does.button('left', down)
  }

  /** Between the first two. */
  private middle(): Place {
    const [a, b] = [...this.on.values()]
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
  }
}
