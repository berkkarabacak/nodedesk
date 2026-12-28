import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Echo, Pointer, pointerScale } from './pointer'

const arrow = { width: 32, height: 32, hotX: 0, hotY: 0, rgba: '' }

describe('The size of the pointer', () => {
  it('is that of the picture', () => {
    expect(pointerScale(arrow, 1, 1)).toBe(1)
    expect(pointerScale({ width: 64, height: 48 }, 0.75, 1)).toBe(0.75)
    expect(pointerScale(arrow, 2, 2)).toBe(2)
  })

  it('stays large enough to be seen and small enough for Windows', () => {
    expect(pointerScale(arrow, 0.3, 1) * 32).toBe(24)
    expect(pointerScale(arrow, 0.3, 1.75) * 32).toBe(42)
    expect(pointerScale({ width: 256, height: 256 }, 1, 1) * 256).toBe(128)
  })

  it('does not blow up tiny pointers', () => {
    expect(pointerScale({ width: 8, height: 16 }, 0.5, 1) * 16).toBe(12)
  })
})

describe('A pointer position', () => {
  it('that this mouse sent is known when it comes back, also a little different', () => {
    const echo = new Echo()
    echo.add({ x: 1000, y: 1000 }, 0)
    echo.add({ x: 9000, y: 9000 }, 100)
    expect(echo.knows({ x: 1020, y: 990 }, 200)).toBe(true)
    expect(echo.knows({ x: 9000, y: 9000 }, 200)).toBe(true)
    expect(echo.knows({ x: 5000, y: 5000 }, 200)).toBe(false)
  })

  it('is forgotten after a while, except where the pointer rests', () => {
    const echo = new Echo()
    echo.add({ x: 1000, y: 1000 }, 0)
    echo.add({ x: 9000, y: 9000 }, 100)
    expect(echo.knows({ x: 1000, y: 1000 }, 5000)).toBe(false)
    expect(echo.knows({ x: 9000, y: 9000 }, 5000)).toBe(true)
  })
})

describe('The pointer', () => {
  let field: HTMLElement
  let image: HTMLImageElement
  let pointer: Pointer
  /** Where a person sees one: at the own hand, drawn into the picture, or not at all. */
  const seen = () => (image.hidden ? '' : 'drawn') + (field.style.cursor === 'none' ? '' : 'own')

  beforeEach(() => {
    vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockReturnValue('data:image/png;base64,AA==')
    field = document.createElement('div')
    image = document.createElement('img')
    pointer = new Pointer(field, image)
    pointer.look(arrow, 1)
  })

  it('follows the hand at once with the look of the other PC', () => {
    pointer.sent({ x: 100, y: 100 })
    pointer.moved({ x: 100, y: 100, shown: true })
    expect(seen()).toBe('own')
    expect(field.style.cursor).toContain('data:image/png')
  })

  it('is drawn when somebody else moves it, and never twice', () => {
    pointer.sent({ x: 100, y: 100 })
    pointer.moved({ x: 30000, y: 65535, shown: true })
    expect(seen()).toBe('drawn')
    expect(image.style.top).toContain('100%')
    pointer.sent({ x: 200, y: 200 })
    expect(seen()).toBe('own')
  })

  it('is hidden when a program there hides it', () => {
    pointer.sent({ x: 100, y: 100 })
    pointer.moved({ x: 100, y: 100, shown: false })
    expect(seen()).toBe('')
    pointer.moved({ x: 30000, y: 100, shown: false })
    expect(seen()).toBe('')
    pointer.moved({ x: 30000, y: 100, shown: true })
    expect(seen()).toBe('drawn')
  })
  it('is drawn at once when a finger moves it from afar, and does not jump back', () => {
    pointer.sent({ x: 20000, y: 100 }, true)
    expect(seen()).toBe('drawn')
    pointer.sent({ x: 40000, y: 100 }, true)
    const left = image.style.left
    pointer.moved({ x: 20000, y: 100, shown: true })
    expect([seen(), image.style.left, pointer.place.x]).toEqual(['drawn', left, 40000])
    // Somebody else moved it.
    pointer.moved({ x: 60000, y: 100, shown: true })
    expect([seen(), pointer.place.x]).toEqual(['drawn', 60000])
    pointer.sent({ x: 100, y: 100 })
    expect([seen(), pointer.place.x]).toEqual(['own', 100])
  })
})
