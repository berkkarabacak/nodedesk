import type { Size } from './geometry'
import { fromBase64 } from './media'
import type { Shape } from './remote'

type Spot = { x: number; y: number }

/** Windows shows no larger pointers for a page. */
const LARGEST = 128
/** The usual size, and how much of it must be left however small the picture is. */
const USUAL = 32
const SMALLEST = 0.75
/** The other PC reports positions in whole pixels, so they come back a little different. */
const NEAR = 150
/** A position that was sent comes back within this time, in milliseconds. */
const TRIP = 1000

/** How much larger or smaller a pointer is drawn than it is on the other PC. */
export function pointerScale(shape: Size, picture: number, density: number): number {
  const edge = Math.max(shape.width, shape.height)
  const wanted = Math.max(edge * picture, Math.min(edge, USUAL) * SMALLEST * density)
  return Math.min(wanted, LARGEST) / edge
}

/** Tells a pointer that follows this mouse from one that is moved by somebody or something else. */
export class Echo {
  private sent: (Spot & { time: number })[] = []

  add({ x, y }: Spot, time = performance.now()) {
    // The last one always counts: the pointer rests there.
    this.sent = [...this.sent.filter(own => time - own.time < TRIP), { x, y, time }]
  }

  knows({ x, y }: Spot, time = performance.now()): boolean {
    const near = (own: Spot) => Math.abs(own.x - x) <= NEAR && Math.abs(own.y - y) <= NEAR
    return this.sent.some((own, n) => near(own) && (n === this.sent.length - 1 || time - own.time < TRIP))
  }
}

/**
 * The pointer of the other PC. Its look becomes the pointer of this window, so
 * that it follows the hand at once. When it moves by itself it is drawn.
 */
export class Pointer {
  private shape: Shape | null = null
  private echo = new Echo()
  private at: Spot = { x: 0, y: 0 }
  private shown = true
  /** No hand is where the pointer is, so it has to be drawn. */
  private alone = false
  /** A finger moves it from somewhere else, like on a touchpad. */
  private afar = false
  private hot = { x: 0, y: 0 }
  private css = 'default'

  /** `field` lies over the picture. `image` shows the pointer when it moves by itself. */
  constructor(private readonly field: HTMLElement, private readonly image: HTMLImageElement) {}

  /** Where it is, as far as anybody here knows. */
  get place(): Spot {
    return this.at
  }

  /** This mouse moved the pointer there, or a finger from `afar`. */
  sent(at: Spot, afar = false) {
    this.echo.add(at)
    this.at = at
    this.afar = afar
    if (!afar && !this.alone) return
    this.alone = afar
    this.apply()
  }

  moved({ x, y, shown }: Spot & { shown: boolean }) {
    const other = !this.echo.knows({ x, y })
    const alone = other || this.afar
    const changed = other || alone !== this.alone || shown !== this.shown
    // What comes back from a finger is late, and the pointer is further already.
    if (other || !this.afar) this.at = { x, y }
    this.shown = shown
    this.alone = alone
    if (changed) this.apply()
  }

  /** `scale` is the size of the picture compared to the screen of the other PC. */
  look(shape: Shape | null, scale: number) {
    this.shape = shape ?? this.shape
    if (!this.shape) return
    const density = window.devicePixelRatio
    const { width, height, hotX, hotY, rgba } = this.shape
    const factor = pointerScale(this.shape, scale, density)
    const own = document.createElement('canvas')
    Object.assign(own, { width, height })
    const fitted = document.createElement('canvas')
    Object.assign(fitted, { width: Math.round(width * factor), height: Math.round(height * factor) })
    try {
      own.getContext('2d')?.putImageData(new ImageData(new Uint8ClampedArray(fromBase64(rgba)), width, height), 0, 0)
      const paper = fitted.getContext('2d')
      if (paper) paper.imageSmoothingQuality = 'high'
      paper?.drawImage(own, 0, 0, fitted.width, fitted.height)
    } catch {
      return
    }
    this.hot = { x: Math.round((hotX * factor) / density), y: Math.round((hotY * factor) / density) }
    this.image.src = fitted.toDataURL()
    this.image.style.width = `${fitted.width / density}px`
    this.css = `image-set(url(${this.image.src}) ${density}x) ${this.hot.x} ${this.hot.y}, default`
    this.apply()
  }

  /** Two pointers would be confusing, so there is one or none. */
  private apply() {
    const { image, field, at, hot } = this
    const drawn = this.shown && this.alone && image.src !== ''
    image.hidden = !drawn
    image.style.left = `calc(${(at.x / 65535) * 100}% - ${hot.x}px)`
    image.style.top = `calc(${(at.y / 65535) * 100}% - ${hot.y}px)`
    field.style.cursor = this.shown && !drawn ? this.css : 'none'
  }
}
