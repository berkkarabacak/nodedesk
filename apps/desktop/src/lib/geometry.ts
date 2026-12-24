export type Size = { width: number; height: number }

const clamp = (value: number, most: number) => Math.min(Math.max(value, 0), most)

/** The picture that a PC with this screen sends for this limit. The same as `fit` in crates/wire. */
export function fit(screen: Size, limit: Size): Size {
  const scale = Math.min(limit.width / screen.width, limit.height / screen.height, 1)
  const even = (length: number) => Math.max(Math.round((length * scale) / 2) * 2, 2)
  return { width: even(screen.width), height: even(screen.height) }
}

/**
 * Where a picture goes, as large as possible and in the middle. Everything is
 * in screen pixels. A picture that almost fits is not scaled, so that it stays sharp.
 */
export function place(picture: Size, area: Size): Size & { left: number; top: number } {
  const best = Math.min(area.width / picture.width, area.height / picture.height)
  const scale = Math.abs(best - 1) < 0.01 ? 1 : best
  const [width, height] = [Math.round(picture.width * scale), Math.round(picture.height * scale)]
  return { width, height, left: Math.floor((area.width - width) / 2), top: Math.floor((area.height - height) / 2) }
}

/** A point of the window as the other PC counts it: 0 to 65535 across its screen. */
export function spot(x: number, y: number, picture: Pick<DOMRect, 'left' | 'top' | 'width' | 'height'>) {
  // The window names the pixel under the pointer, and the last one lies a pixel before the edge.
  const pixel = 1 / (globalThis.devicePixelRatio || 1)
  const across = (x - picture.left) / Math.max(picture.width - pixel, pixel)
  const down = (y - picture.top) / Math.max(picture.height - pixel, pixel)
  return {
    x: clamp(Math.round(across * 65535), 65535),
    y: clamp(Math.round(down * 65535), 65535),
    inside: across >= 0 && x <= picture.left + picture.width && down >= 0 && y <= picture.top + picture.height,
  }
}
