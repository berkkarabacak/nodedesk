import { expect, it } from 'vitest'
import { begin, nothing, turn, type Tabs, type Turn } from './tabs'

const pc = (id: string) => ({ id, name: id.toUpperCase() })
const after = (...turns: Turn[]) => turns.reduce(turn, nothing)
const abc = after({ t: 'open', pc: pc('a') }, { t: 'open', pc: pc('b') }, { t: 'open', pc: pc('c') })
const ids = ({ open }: Tabs) => open.map(({ pc }) => pc.id).join('')

it('brings a PC to the front when it opens, and opens it only once', () => {
  expect([ids(abc), abc.front]).toEqual(['abc', 3])
  const again = turn(abc, { t: 'open', pc: pc('a') })
  expect([ids(again), again.front]).toEqual(['abc', 1])
})

it('goes round, also over the start page', () => {
  const fronts = (by: 1 | -1) => [1, 2, 3, 4].map((_, n) => after(...abc.open.map(({ pc }) => ({ t: 'open', pc }) as const), ...Array<Turn>(n + 1).fill({ t: 'step', by })).front)
  expect(fronts(1)).toEqual([0, 1, 2, 3])
  expect(fronts(-1)).toEqual([2, 1, 0, 3])
  expect(turn(nothing, { t: 'step', by: 1 }).front).toBe(0)
})

it('goes to the next PC when the one in front is closed, and stays where it is when another one is', () => {
  const close = (tabs: Tabs, tab: number) => turn(tabs, { t: 'close', tab })
  const at = (tab: number) => turn(abc, { t: 'front', tab })
  expect([at(1), at(2), at(3)].map(tabs => close(tabs, tabs.front).front)).toEqual([2, 3, 2])
  expect(close(at(1), 2)).toMatchObject({ front: 1 })
  expect(close(at(0), 2)).toMatchObject({ front: 0 })
  expect(close(close(close(abc, 3), 2), 1)).toMatchObject({ open: [], front: 0 })
  expect(close(abc, 9)).toBe(abc)
})

it('never gives a number twice, because the last words of a closed tab may still come', () => {
  const next = turn(turn(abc, { t: 'close', tab: 3 }), { t: 'open', pc: pc('d') })
  expect(next.front).toBe(4)
  expect(turn(turn(abc, { t: 'none' }), { t: 'open', pc: pc('a') }).front).toBe(4)
  expect(turn(next, { t: 'going', tab: 3, going: 'over' })).toEqual(next)
})

it('knows how it goes with each one, and goes to none that is not there', () => {
  expect(turn(abc, { t: 'going', tab: 2, going: 'over' }).open.map(({ going }) => going)).toEqual(['busy', 'over', 'busy'])
  expect(turn(abc, { t: 'front', tab: 7 })).toBe(abc)
  expect(turn(abc, { t: 'none' })).toMatchObject({ open: [], front: 0 })
})

it('takes a PC back from a window of its own, but not a second time', () => {
  const back = (id: string, tab: number) => ({ t: 'back', pc: pc(id), tab, handed: true }) as const
  const four = turn(abc, back('d', 99))
  expect([ids(four), four.front, four.last, four.open[3]]).toEqual(['abcd', 99, 3, { tab: 99, pc: pc('d'), going: 'busy', handed: true }])
  expect(turn(abc, back('b', 99))).toEqual({ ...abc, front: 2 })
  expect(turn(abc, { t: 'out', tab: 2, pulled: true }).open.map(({ out }) => out)).toEqual([undefined, { pulled: true }, undefined])
})

it('begins with numbers that no earlier page has given', () => {
  const tab = (now: number) => turn(begin(now), { t: 'open', pc: pc('a') }).front
  expect([tab(1_798_760_860_400), tab(1_798_760_861_400)]).toEqual([1_798_760_861, 1_798_760_862])
})
