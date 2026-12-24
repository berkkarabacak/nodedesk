import { describe, expect, it } from 'vitest'
import { fit, place, spot } from './geometry'

const size = (width: number, height: number) => ({ width, height })

describe('Sizes', () => {
  it('expects the pictures that crates/wire makes', () => {
    expect(fit(size(2880, 1800), size(1920, 1920))).toEqual(size(1920, 1200))
    expect(fit(size(1366, 768), size(4000, 4000))).toEqual(size(1366, 768))
    expect(fit(size(1920, 1080), size(1000, 5000))).toEqual(size(1000, 562))
  })

  it('shows a picture as large as possible, in the middle and with the right shape', () => {
    expect(place(size(1000, 500), size(2000, 2000))).toEqual({ width: 2000, height: 1000, left: 0, top: 500 })
    expect(place(size(1000, 500), size(300, 100))).toEqual({ width: 200, height: 100, left: 50, top: 0 })
  })

  it('does not scale a picture that was made for this window', () => {
    expect(place(size(1504, 940), size(1505, 1183))).toEqual({ width: 1504, height: 940, left: 0, top: 121 })
  })
})

describe('Points', () => {
  const picture = { left: 100, top: 50, width: 801, height: 501 }

  it('are counted from the first pixel to the last', () => {
    expect(spot(100, 50, picture)).toEqual({ x: 0, y: 0, inside: true })
    expect(spot(500, 300, picture)).toEqual({ x: 32768, y: 32768, inside: true })
    expect(spot(900, 550, picture)).toEqual({ x: 65535, y: 65535, inside: true })
    // A picture can begin between two pixels.
    expect(spot(900, 550, { ...picture, left: 99.5, top: 49.5 })).toEqual({ x: 65535, y: 65535, inside: true })
  })

  it('beside the picture lie on its edge', () => {
    expect(spot(0, 300, picture)).toEqual({ x: 0, y: 32768, inside: false })
    expect(spot(901, 9999, picture)).toEqual({ x: 65535, y: 65535, inside: false })
  })

  it('are numbers even before there is a picture', () => {
    expect(spot(5, 5, { left: 0, top: 0, width: 0, height: 0 })).toMatchObject({ x: 65535, y: 65535 })
  })
})
