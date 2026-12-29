import { describe, expect, it } from 'vitest'
import { lay, moved, pull, sees } from './zoom'

const picture = { width: 2000, height: 1000 }
const area = { width: 1000, height: 1200 }
const room = { left: 0, top: 50, right: 1000, bottom: 650 }

describe('A picture that is larger than its room', () => {
  it('lies in the middle where it has room, and shows what the eye looks at where it has none', () => {
    const left = (x: number) => lay(picture, area, { x, y: 0 }).left
    expect([left(0), left(0.5), left(1)].map(Math.abs)).toEqual([0, 500, 1000])
    expect(lay(picture, area, { x: 1, y: 1 })).toEqual({ ...picture, left: -1000, top: 100 })
  })

  it('moves only while the pointer is near an edge, and quicker the nearer it is', () => {
    expect(pull(500, 300, room)).toEqual({ x: 0, y: 0 })
    expect(pull(0, 300, room).x).toBeLessThan(pull(20, 300, room).x)
    expect(pull(20, 300, room).x).toBeLessThan(0)
    expect(pull(1000, 650, room)).toEqual({ x: 1400, y: 1400 })
    // Somebody drags something out of the window.
    expect(pull(5000, 300, room)).toEqual(pull(1000, 300, room))
  })

  it('never moves further than to its end', () => {
    expect(moved({ x: 0.5, y: 0.5 }, { x: 100, y: 100 }, picture, area)).toEqual({ x: 0.6, y: 0.5 })
    expect(moved({ x: 0.5, y: 0.5 }, { x: 9999, y: 0 }, picture, area).x).toBe(1)
    expect(moved({ x: 0.5, y: 0.5 }, { x: -9999, y: 0 }, picture, area).x).toBe(0)
  })

  it('follows a pointer that a finger moves out of sight, and only then', () => {
    expect(sees({ x: 0, y: 0 }, { x: 0.2, y: 0.5 }, picture, area, 50)).toEqual({ x: 0, y: 0 })
    expect(sees({ x: 0, y: 0 }, { x: 0.6, y: 0.5 }, picture, area, 50).x).toBeCloseTo(0.25)
    expect(sees({ x: 1, y: 0 }, { x: 0.2, y: 0.5 }, picture, area, 50).x).toBeCloseTo(0.35)
    expect(sees({ x: 0, y: 0 }, { x: 1, y: 1 }, picture, area, 50).x).toBe(1)
  })
})
