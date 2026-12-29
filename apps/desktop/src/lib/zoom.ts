import type { Size } from './geometry'

/** The whole picture, as large as it fits, or so many pixels of this screen for each one of the other PC. */
export type Zoom = 'fit' | '1' | '1.5' | '2'

/** From so many points before the edge of the room on, the picture moves. */
const EDGE = 40
/** Points in a second, right at the edge. */
const PACE = 1400

/** Which part of a picture is seen that is larger than its room: 0 is its left or upper end, 1 the other one. */
export type Eye = { x: number; y: number }

const inside = (value: number) => Math.min(Math.max(value, 0), 1)

/** Where a picture of this size goes. In the middle if it has room, otherwise as far to the side as the eye looks. */
export function lay(picture: Size, area: Size, eye: Eye): Size & { left: number; top: number } {
  const start = (length: number, room: number, look: number) => Math.round((room - length) * (length > room ? look : 0.5))
  return { ...picture, left: start(picture.width, area.width, eye.x), top: start(picture.height, area.height, eye.y) }
}

/** How quickly the picture moves for a pointer there, in points for each second. Nothing where the pointer is away from every edge. */
export function pull(x: number, y: number, room: Pick<DOMRect, 'left' | 'top' | 'right' | 'bottom'>): Eye {
  const near = (from: number, to: number) => inside((to - from) / EDGE)
  const along = (at: number, start: number, end: number) => PACE * (near(end - EDGE, at) - near(at, start + EDGE))
  return { x: along(x, room.left, room.right), y: along(y, room.top, room.bottom) }
}

/** The eye after the picture has moved so many pixels. */
export function moved(eye: Eye, by: Eye, picture: Size, area: Size): Eye {
  const along = (at: number, way: number, length: number, room: number) => (length > room ? inside(at + way / (length - room)) : at)
  return { x: along(eye.x, by.x, picture.width, area.width), y: along(eye.y, by.y, picture.height, area.height) }
}

/** The eye that sees this place of the picture, 0 to 1 in both directions, with as little movement as possible. */
export function sees(eye: Eye, place: Eye, picture: Size, area: Size, margin: number): Eye {
  const along = (at: number, spot: number, length: number, room: number) => {
    if (length <= room) return at
    const [start, here] = [(length - room) * at, length * spot]
    const wanted = Math.min(Math.max(start, here + margin - room), here - margin)
    return inside(wanted / (length - room))
  }
  return { x: along(eye.x, place.x, picture.width, area.width), y: along(eye.y, place.y, picture.height, area.height) }
}
