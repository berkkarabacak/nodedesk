import { describe, expect, it } from 'vitest'
import { percent } from './level'
import { inOrder, problemOf } from './microphone'

describe('What the microphone hears', () => {
  it('goes over in its order, and old words are left out when it takes too long', async () => {
    const said: number[][] = []
    let next: (() => void)[] = []
    const say = inOrder(async samples => {
      said.push([...samples])
      await new Promise<void>(done => next.push(done))
    })
    const arrive = async () => { next.forEach(done => done()); next = []; await new Promise(done => setTimeout(done)) }
    say(Int16Array.from([1, 2]))
    say(Int16Array.from([3]))
    say(Int16Array.from([4]))
    expect(said).toEqual([[1, 2]])
    await arrive()
    expect(said).toEqual([[1, 2], [3, 4]])
    for (let n = 0; n < 30; n++) say(Int16Array.from([n]))
    await arrive()
    expect(said[2]).toEqual([20, 21, 22, 23, 24, 25, 26, 27, 28, 29])
  })

  it('goes on after something went wrong', async () => {
    let times = 0
    const say = inOrder(async () => { times++; throw 'closed' })
    say(Int16Array.from([1]))
    await new Promise(done => setTimeout(done))
    say(Int16Array.from([2]))
    expect(times).toBe(2)
  })

  it('is as loud as the other PC would say', () => {
    expect([0, 0.0005, 0.001, 0.0316, 1, 2].map(percent)).toEqual([0, 0, 0, 50, 100, 100])
  })

  it('has a reason if it does not work', () => {
    expect(['NotAllowedError', 'NotFoundError', 'NotReadableError'].map(name => problemOf(new DOMException('', name)))).toEqual(['refused', 'none', 'failed'])
    expect(problemOf(new TypeError())).toBe('failed')
  })
})
