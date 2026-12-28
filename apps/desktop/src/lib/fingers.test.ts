import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Fingers } from './fingers'

let fingers: Fingers
let did: string[]
/** What is down now. */
let down: string[]
let now: number

const news = () => did.splice(0)
const rest = (milliseconds: number) => { now += milliseconds; vi.advanceTimersByTime(milliseconds) }
const finger = (id = 1) => ({
  down: (x: number, y: number, pad: boolean) => fingers.down(id, { x, y }, now, pad),
  move: (x: number, y: number, after = 16) => { rest(after); fingers.move(id, { x, y }, now) },
  up: () => fingers.up(id, now),
})

beforeEach(() => {
  vi.useFakeTimers()
  now = 1000
  did = []
  down = []
  fingers = new Fingers({
    at: (x, y) => did.push(`at ${x} ${y}`),
    by: (dx, dy) => did.push(`by ${Math.round(dx)} ${Math.round(dy)}`),
    button(button, on) {
      did.push(`${button} ${on ? 'down' : 'up'}`)
      down = on ? [...down, button] : down.filter(one => one !== button)
    },
    scroll: (dx, dy) => did.push(`scroll ${dx} ${dy}`),
  })
})
afterEach(() => { vi.useRealTimers() })

const click = ['left down', 'left up']
const rightClick = ['right down', 'right up']

describe('A finger on the picture', () => {
  const one = finger(1), two = finger(2)
  const on = (x: number, y: number) => one.down(x, y, false)

  it('presses what is below it, where it came down', () => {
    on(100, 100)
    expect(news()).toEqual([])
    one.move(104, 103)
    one.up()
    expect(news()).toEqual(['at 100 100', ...click])
  })

  it('presses twice at the same place, but not somewhere else or later', () => {
    const tap = (x: number, y: number) => { on(x, y); rest(50); one.up() }
    tap(100, 100)
    rest(100)
    tap(110, 95)
    expect(news()).toEqual(['at 100 100', ...click, 'at 100 100', ...click])
    tap(200, 100)
    rest(600)
    tap(205, 100)
    expect(news()).toEqual(['at 200 100', ...click, 'at 205 100', ...click])
  })

  it('drags from where it came down', () => {
    on(100, 100)
    one.move(120, 100)
    one.move(150, 110)
    expect(news()).toEqual(['at 100 100', 'left down', 'at 120 100', 'at 150 110'])
    // A second finger means nothing then, and does not end it.
    two.down(300, 300, false)
    two.up()
    one.move(160, 110)
    one.up()
    expect(news()).toEqual(['at 160 110', 'left up'])
  })

  it('right-clicks when it has rested and is lifted, and drags when it moves then', () => {
    on(100, 100)
    rest(600)
    expect(news()).toEqual(['at 100 100'])
    one.move(108, 100)
    one.up()
    expect(news()).toEqual(['at 100 100', ...rightClick])
    on(100, 100)
    rest(600)
    one.move(140, 100)
    one.up()
    expect(news()).toEqual(['at 100 100', 'at 100 100', 'left down', 'at 140 100', 'left up'])
  })

  it('scrolls with a second one, and presses nothing', () => {
    on(100, 100)
    two.down(200, 100, false)
    one.move(100, 130)
    two.move(200, 130)
    expect(news()).toEqual(['at 150 100', 'scroll 0 15'])
    one.move(90, 120)
    expect(news()).toEqual(['scroll -5 -5'])
    one.up()
    two.move(200, 300)
    two.up()
    expect(news()).toEqual([])
    on(100, 100)
    one.up()
    expect(news()).toEqual(['at 100 100', ...click])
  })

  it('right-clicks with a second one that is lifted soon', () => {
    on(100, 100)
    two.down(200, 100, false)
    rest(100)
    two.up()
    one.up()
    expect(news()).toEqual(['at 150 100', ...rightClick])
    on(100, 100)
    two.down(200, 100, false)
    rest(700)
    two.up()
    one.up()
    expect(news()).toEqual([])
  })

  it('means nothing with a third one', () => {
    on(100, 100)
    two.down(200, 100, false)
    finger(3).down(300, 100, false)
    two.up()
    finger(3).up()
    one.up()
    expect(news()).toEqual([])
  })
})

describe('A finger on the touchpad', () => {
  const one = finger(1), two = finger(2)
  const on = (x: number, y: number) => one.down(x, y, true)

  it('moves the pointer, a quick one further', () => {
    on(100, 100)
    one.move(110, 100)
    one.move(120, 100, 1000)
    expect(news()).toEqual(['by 10 0'])
    one.move(140, 100, 10)
    expect(news()).toEqual(['by 50 0'])
    one.up()
    expect(news()).toEqual([])
  })

  it('clicks where the pointer is, and lets go a moment later', () => {
    on(100, 100)
    one.up()
    expect(news()).toEqual(['left down'])
    rest(300)
    expect(news()).toEqual(['left up'])
  })

  it('clicks twice, and drags after a tap', () => {
    on(100, 100)
    one.up()
    rest(100)
    on(100, 100)
    one.up()
    rest(300)
    expect(news()).toEqual(['left down', 'left up', 'left down', 'left up'])
    on(100, 100)
    one.up()
    rest(100)
    on(100, 100)
    rest(1000)
    one.move(110, 100)
    one.move(120, 100, 1000)
    one.up()
    expect(news()).toEqual(['left down', 'by 10 0', 'left up'])
  })

  it('right-clicks when it has rested, but not when it was forgotten there', () => {
    on(100, 100)
    rest(700)
    one.up()
    expect(news()).toEqual(rightClick)
    on(100, 100)
    rest(3000)
    one.up()
    expect(news()).toEqual([])
  })

  it('scrolls where the pointer is, and right-clicks there with two', () => {
    on(100, 100)
    two.down(200, 100, true)
    one.move(100, 130)
    two.move(200, 130)
    expect(news()).toEqual(['scroll 0 15'])
    two.up()
    one.up()
    on(100, 100)
    two.down(200, 100, true)
    two.up()
    one.up()
    expect(news()).toEqual(rightClick)
  })
})

describe('Nothing stays down', () => {
  const one = finger(1), two = finger(2)
  /** Everything that can be going on. */
  const doing: Record<string, () => void> = {
    dragging: () => { one.down(100, 100, false); one.move(150, 100) },
    'dragging after a rest': () => { one.down(100, 100, false); rest(600); one.move(150, 100) },
    'a tap on the touchpad': () => { one.down(100, 100, true); one.up() },
    'a second tap on the touchpad': () => { one.down(100, 100, true); one.up(); one.down(100, 100, true) },
    'dragging on the touchpad': () => { one.down(100, 100, true); one.up(); one.down(100, 100, true); one.move(150, 100) },
  }

  it.each(Object.entries(doing))('after %s when everything ends early', (_, begin) => {
    begin()
    expect(down).toEqual(['left'])
    fingers.cancel()
    expect(down).toEqual([])
    news()
    // The finger may still be there. It means nothing any more, also after a while.
    rest(2000)
    one.move(300, 300)
    one.up()
    expect(news()).toEqual([])
    one.down(100, 100, false)
    one.up()
    expect(news()).toEqual(['at 100 100', ...click])
  })

  it('when Windows takes the finger away', () => {
    doing.dragging()
    fingers.gone(1)
    expect(down).toEqual([])
    doing['dragging on the touchpad']()
    fingers.gone(1)
    expect(down).toEqual([])
  })

  it('when nobody heard that a finger was lifted', () => {
    doing.dragging()
    fingers.forget()
    expect(down).toEqual([])
    news()
    two.down(200, 200, false)
    two.up()
    expect(news()).toEqual(['at 200 200', ...click])
  })

  it('whatever fingers do', () => {
    // Always the same numbers, so that a failure can be seen again.
    let seed = 7
    const random = (most: number) => (seed = (seed * 48271) % 2147483647) % most
    for (let round = 0; round < 3000; round++) {
      const one = finger(random(3))
      const pad = round % 400 < 200
      const act = random(12)
      if (act < 3) one.down(random(500), random(500), pad)
      else if (act < 7) one.move(random(500), random(500), random(40))
      else if (act < 10) one.up()
      else if (act === 10) rest(random(700))
      else fingers.cancel()
      expect(down.length).toBeLessThan(2)
      if (round % 50 < 49) continue
      for (const id of [0, 1, 2]) finger(id).up()
      rest(300)
      expect(down).toEqual([])
    }
    // Every button that went down came up again.
    const count = (what: string) => did.filter(one => one === what).length
    expect(count('left down')).toBeGreaterThan(20)
    expect(count('left down')).toBe(count('left up'))
    expect(count('right down')).toBe(count('right up'))
  })
})
