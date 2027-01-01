import { describe, expect, it } from 'vitest'
import { topLevel } from './safety'

describe('page safety', () => {
  it('runs only at the top level', () => {
    expect(topLevel(window)).toBe(true)
    const frame = {} as Window
    Object.defineProperties(frame, { self: { value: frame }, top: { value: window } })
    expect(topLevel(frame)).toBe(false)
  })
})
