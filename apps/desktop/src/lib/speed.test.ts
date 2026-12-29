import { expect, it } from 'vitest'
import { Pace } from './speed'

const last = (...times: number[]) => {
  const pace = new Pace()
  return times.map(ms => pace.add(ms)).at(-1)
}

it('says how quick a connection usually is, and not how quick its last answer was', () => {
  expect(last(20, 30, 25)).toBe('good')
  expect(last(20, 30, 25, 900)).toBe('good')
  expect(last(200, 210, 190)).toBe('slow')
  expect(last(150, 150, 150)).toBe('slow')
  expect(last(400, 500, 600, 20)).toBe('verySlow')
})

it('waits for three answers, and begins anew after a break', () => {
  expect(last(900, 900)).toBe('good')
  const pace = new Pace()
  for (let n = 0; n < 5; n++) pace.add(900)
  pace.forget()
  expect(pace.add(900)).toBe('good')
})
