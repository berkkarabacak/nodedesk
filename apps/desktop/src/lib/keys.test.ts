import { describe, expect, it } from 'vitest'
import { meaning } from './keys'

const press = (key: string, keyCode: number, held = '') => ({
  key, keyCode,
  ctrlKey: held.includes('ctrl'), altKey: held.includes('alt'), metaKey: held.includes('win'),
  getModifierState: (name: string) => name === 'AltGraph' && held.includes('altgr'),
})

describe('Keys', () => {
  it('that write something are sent as text', () => {
    for (const key of ['a', 'A', '1', '!', 'ß', 'ç', 'я', '日']) expect(meaning(press(key, 65), false), key).toBe('text')
  })

  it('that do something are sent as keys of Windows', () => {
    const named = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27, ArrowLeft: 37, Delete: 46, F1: 112, F12: 123, Shift: 16, Control: 17, Alt: 18, ContextMenu: 93 }
    for (const [key, code] of Object.entries(named)) expect(meaning(press(key, code), false), key).toBe(code)
    expect(meaning(press(' ', 32), false)).toBe(32)
  })

  it('together with Ctrl or Alt are never text', () => {
    expect(meaning(press('c', 67, 'ctrl'), false)).toBe(67)
    expect(meaning(press('é', 50, 'alt'), false)).toBe(50)
    expect(meaning(press('F4', 115, 'alt'), false)).toBe(115)
  })

  it('together with AltGr are text, although Windows says Ctrl and Alt', () => {
    expect(meaning(press('€', 69, 'ctrl alt altgr'), false)).toBe('text')
    expect(meaning(press('AltGraph', 18, 'ctrl alt altgr'), false)).toBeNull()
  })

  it('that only prepare a letter are left to Windows', () => {
    expect(meaning(press('Dead', 220), false)).toBe('text')
    expect(meaning(press('Process', 229), false)).toBe('text')
  })

  it('that a program presses to write a character are text', () => {
    expect(meaning(press('Unidentified', 231), false)).toBe('text')
  })

  it('for this PC stay here', () => {
    const own = { CapsLock: 20, NumLock: 144, ScrollLock: 145, AudioVolumeUp: 175, MediaPlayPause: 179, BrowserBack: 166 }
    for (const [key, code] of Object.entries(own)) expect(meaning(press(key, code), true), key).toBeNull()
  })

  it('with the Windows sign go to the other PC only when Windows gives them away', () => {
    expect(meaning(press('Meta', 91, 'win'), false)).toBeNull()
    expect(meaning(press('e', 69, 'win'), false)).toBeNull()
    expect(meaning(press('Meta', 91, 'win'), true)).toBe(91)
    expect(meaning(press('e', 69, 'win'), true)).toBe(69)
  })

  it('that nobody knows are left out', () => {
    expect(meaning(press('Unidentified', 0), false)).toBeNull()
    expect(meaning(press('LaunchApplication9', 255), false)).toBeNull()
  })
})
