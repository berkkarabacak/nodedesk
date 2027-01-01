import { describe, expect, it } from 'vitest'
import { jumps, keysOf, shown, wrong } from './jumps'
import type { Choices } from './remote'

const press = (key: string, keyCode: number, held: string, altGraph = false) => keysOf({
  key, keyCode, ctrlKey: held.includes('c'), altKey: held.includes('a'), shiftKey: held.includes('s'), metaKey: held.includes('m'),
  getModifierState: name => name === 'AltGraph' && altGraph,
})
const device = (id: string, name: string, platform: 'windows' | 'android' = 'windows') => ({ id, name, platform })
const devices = [device('o', 'Office'), device('p', 'My phone', 'android'), device('l', 'Laptop')]
const kept = (jumps: Record<string, string>) => ({ jumps }) as unknown as Choices

describe('Keys for changing between PCs', () => {
  it('need two of Ctrl, Alt and Shift', () => {
    expect([press('PageDown', 34, 'ca'), press('k', 75, 'cs'), press('F5', 116, 'as'), press('ArrowLeft', 37, 'cas')])
      .toEqual(['Ctrl+Alt+PageDown', 'Ctrl+Shift+K', 'Alt+Shift+F5', 'Ctrl+Alt+Shift+ArrowLeft'])
    expect([press('k', 75, 'c'), press('k', 75, ''), press('Enter', 13, 'ca'), press('k', 75, 'cam')]).toEqual([null, null, null, null])
  })

  it('are the same whatever the keyboard writes with them, and AltGr writes', () => {
    expect([press('€', 69, 'ca'), press('!', 49, 'cs')]).toEqual(['Ctrl+Alt+E', 'Ctrl+Shift+1'])
    expect(press('@', 50, 'ca', true)).toBeNull()
  })

  it('are there from the start, for each PC by its name', () => {
    expect(jumps(undefined, devices).map(({ to, keys }) => [to, keys])).toEqual([
      ['next', 'Ctrl+Alt+PageDown'], ['previous', 'Ctrl+Alt+PageUp'], ['l', 'Ctrl+Alt+1'], ['o', 'Ctrl+Alt+2'],
    ])
    const many = Array.from({ length: 11 }, (_, at) => device(`${at}`, String.fromCharCode(65 + at)))
    expect(jumps(null, many).slice(-3).map(({ keys }) => keys)).toEqual(['Ctrl+Alt+9', '', ''])
  })

  it('are those of the person, and never for two', () => {
    const all = jumps(kept({ o: 'Ctrl+Alt+1', next: '' }), devices)
    expect(all.map(({ keys }) => keys)).toEqual(['', 'Ctrl+Alt+PageUp', '', 'Ctrl+Alt+1'])
    expect(wrong('Ctrl+Alt+1', 'l', all)).toBe('Ctrl+Alt+1 is already there for “Office”.')
    expect(wrong('Ctrl+Alt+1', 'o', all)).toBe('')
    expect(wrong('Ctrl+Alt+Home', 'o', all)).toBe('NodeDesk needs Ctrl+Alt+Home for something else.')
    expect(shown('Ctrl+Alt+ArrowLeft')).toBe('Ctrl+Alt+Left')
  })
})
