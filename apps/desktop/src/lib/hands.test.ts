import { fireEvent } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { hands } from './hands'
import type { Input } from './remote'

let field: HTMLTextAreaElement
let sent: Input[]
let ours: ReturnType<typeof hands>
let touchpad: boolean
/** Where the pointer of the other PC is. */
let pointer: { x: number; y: number }

/** What was sent since the last time, after the next picture of this window. */
function news() {
  vi.advanceTimersToNextFrame()
  return sent.splice(0)
}
const key = (vk: number, down: boolean) => ({ k: 'key', vk, down })
const release = { k: 'release' }

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] })
  field = document.createElement('textarea')
  document.body.replaceChildren(field)
  sent = []
  touchpad = false
  pointer = { x: 30000, y: 30000 }
  // One pixel is a hundred steps.
  const picture = { left: 100, top: 100, width: 656.35, height: 656.35 } as DOMRect
  ours = hands(field, () => picture, input => sent.push(input), { whole: () => false, touchpad: () => touchpad, pointer: () => pointer, density: () => 2 })
})

describe('The mouse', () => {
  const at = (x: number, y: number, buttons = 0) => ({ clientX: 100 + x, clientY: 100 + y, buttons })

  it('sends one place for each picture of this window, the newest', () => {
    fireEvent.pointerMove(field, at(1, 1))
    fireEvent.pointerMove(field, at(2, 2))
    fireEvent.pointerMove(field, at(3, 4))
    expect(sent).toEqual([])
    expect(news()).toEqual([{ k: 'move', x: 300, y: 400 }])
    expect(news()).toEqual([])
  })

  it('presses where the pointer is, without waiting', () => {
    fireEvent.pointerMove(field, at(1, 1))
    fireEvent.pointerDown(field, at(5, 5, 1))
    fireEvent.pointerUp(field, at(5, 5, 0))
    expect(sent).toEqual([
      { k: 'move', x: 500, y: 500 }, { k: 'button', button: 'left', down: true },
      { k: 'move', x: 500, y: 500 }, { k: 'button', button: 'left', down: false },
    ])
  })

  it('knows every button, also when several are held', () => {
    fireEvent.pointerDown(field, at(1, 1, 2))
    // While one button is down, others are only announced as a movement.
    fireEvent.pointerMove(field, at(1, 1, 2 | 4))
    fireEvent.pointerMove(field, at(1, 1, 4))
    fireEvent.pointerUp(field, at(1, 1, 0))
    expect(sent.filter(input => input.k === 'button')).toEqual([
      { k: 'button', button: 'right', down: true }, { k: 'button', button: 'middle', down: true },
      { k: 'button', button: 'right', down: false }, { k: 'button', button: 'middle', down: false },
    ])
  })

  it('uses the keys for back and forward for the buttons on its side', () => {
    fireEvent.pointerDown(field, at(1, 1, 8))
    fireEvent.pointerUp(field, at(1, 1, 0))
    fireEvent.pointerDown(field, at(1, 1, 16))
    expect(sent.filter(input => input.k === 'key')).toEqual([key(166, true), key(166, false), key(167, true)])
  })

  it('does nothing beside the picture, but does not lose what it drags', () => {
    fireEvent.pointerMove(field, at(-5, 10))
    fireEvent.pointerDown(field, at(-5, 10, 1))
    fireEvent.pointerUp(field, at(-5, 10, 0))
    expect(news()).toEqual([])
    fireEvent.pointerDown(field, at(1, 1, 1))
    news()
    fireEvent.pointerMove(field, at(-50, 9000, 1))
    expect(news()).toEqual([{ k: 'move', x: 0, y: 65535 }])
  })

  it('does not press what went down somewhere else in this window', () => {
    fireEvent.pointerMove(field, at(1, 1, 1))
    fireEvent.pointerMove(field, at(2, 2, 1))
    fireEvent.pointerUp(field, at(3, 3, 0))
    expect(news()).toEqual([{ k: 'move', x: 300, y: 300 }])
  })

  it('turns the wheel in steps of Windows and adds up small ones', () => {
    const turn = (x: number, y: number) => {
      const event = new WheelEvent('wheel', { cancelable: true })
      fireEvent(field, Object.assign(event, { wheelDeltaX: x, wheelDeltaY: y }))
      expect(event.defaultPrevented).toBe(true)
    }
    turn(0, -120)
    turn(0, -120)
    expect(news()).toEqual([{ k: 'wheel', dx: 0, dy: -240 }])
    turn(120, 0)
    expect(news()).toEqual([{ k: 'wheel', dx: -120, dy: 0 }])
    turn(0, 0.4)
    expect(news()).toEqual([])
    turn(0, 0.4)
    expect(news()).toEqual([{ k: 'wheel', dx: 0, dy: 1 }])
  })
})

describe('The keyboard', () => {
  const down = (name: string, code: string, keyCode: number, more = {}) => fireEvent.keyDown(field, { key: name, code, keyCode, ...more })
  const up = (name: string, code: string, keyCode: number) => fireEvent.keyUp(field, { key: name, code, keyCode })

  it('sends keys down and up and keeps them from this window', () => {
    expect(down('Tab', 'Tab', 9)).toBe(false)
    expect(down('Tab', 'Tab', 9, { repeat: true })).toBe(false)
    expect(up('Tab', 'Tab', 9)).toBe(false)
    expect(news()).toEqual([key(9, true), key(9, true), key(9, false)])
  })

  it('lets Windows write and sends what came of it', () => {
    expect(down('é', 'Digit2', 50)).toBe(true)
    fireEvent.input(field, { target: { value: 'é' } })
    up('é', 'Digit2', 50)
    expect(news()).toEqual([{ k: 'text', text: 'é' }])
    expect(field.value).toBe('')
  })

  it('writes what other programs write into this window', () => {
    expect(down('Unidentified', '', 231)).toBe(true)
    // The first half of one character.
    fireEvent.input(field, { target: { value: '\ud83d' } })
    expect(news()).toEqual([])
    fireEvent.input(field, { target: { value: '👋' } })
    expect(news()).toEqual([{ k: 'text', text: '👋' }])
  })

  it('lets go of every key that another program pressed', () => {
    down('Control', '', 17, { ctrlKey: true })
    down('v', '', 86, { ctrlKey: true })
    up('v', '', 86)
    up('Control', '', 17)
    expect(news()).toEqual([key(17, true), key(86, true), key(86, false), key(17, false)])
  })

  it('waits until a word of an input method is finished', () => {
    fireEvent(field, Object.assign(new InputEvent('input', { isComposing: true })))
    field.value = 'に'
    fireEvent(field, new InputEvent('input', { isComposing: true }))
    expect(news()).toEqual([])
    field.value = '日本'
    fireEvent.compositionEnd(field)
    expect(news()).toEqual([{ k: 'text', text: '日本' }])
  })

  it('writes an accent alone with the space bar', () => {
    down('Dead', 'Backquote', 192)
    expect(down(' ', 'Space', 32)).toBe(true)
    fireEvent.input(field, { target: { value: '^' } })
    expect(news()).toEqual([{ k: 'text', text: '^' }])
    expect(down(' ', 'Space', 32)).toBe(false)
    expect(news()).toEqual([key(32, true)])
  })

  it('does not leave Ctrl pressed after AltGr', () => {
    down('Control', 'ControlLeft', 17, { ctrlKey: true })
    down('AltGraph', 'AltRight', 18, { ctrlKey: true, altKey: true, modifierAltGraph: true })
    expect(news()).toEqual([key(17, true), key(17, false)])
    up('Control', 'ControlLeft', 17)
    expect(news()).toEqual([])
  })

  it('lets go of everything when the focus leaves', () => {
    down('Alt', 'AltLeft', 18, { altKey: true })
    fireEvent.blur(field)
    up('Alt', 'AltLeft', 18)
    expect(news()).toEqual([key(18, true), release])
  })

  it('stops listening at the end, and lets go of everything', () => {
    down('Tab', 'Tab', 9)
    fireEvent.pointerMove(field, { clientX: 150, clientY: 150 })
    ours.end()
    down('Tab', 'Tab', 9)
    expect(news()).toEqual([key(9, true), release])
  })
})

describe('Fingers', () => {
  let time = 1000
  /** One pixel of the window is a hundred steps, and two pixels of the other PC. */
  const touch = (name: string, x: number, y: number, id = 1) => {
    const event = new PointerEvent(name, { pointerType: 'touch', pointerId: id, isPrimary: id === 1, clientX: 100 + x, clientY: 100 + y, bubbles: true })
    Object.defineProperty(event, 'timeStamp', { value: time += 16 })
    fireEvent(field, event)
  }
  const move = (x: number, y: number) => ({ k: 'move', x, y })
  const button = (button: string, down: boolean) => ({ k: 'button', button, down })
  const click = [button('left', true), button('left', false)]

  it('press what is below them and give the picture the keyboard', () => {
    touch('pointerdown', 10, 20)
    expect(field).toHaveFocus()
    expect(news()).toEqual([])
    touch('pointerup', 10, 20)
    expect(sent.splice(0)).toEqual([move(1000, 2000), ...click])
  })

  it('drag, one place for each picture of this window', () => {
    touch('pointerdown', 10, 10)
    touch('pointermove', 30, 10)
    expect(sent.splice(0)).toEqual([move(1000, 1000), button('left', true)])
    touch('pointermove', 40, 10)
    touch('pointermove', 50, 10)
    expect(news()).toEqual([move(5000, 1000)])
    touch('pointerup', 50, 10)
    expect(sent.splice(0)).toEqual([button('left', false)])
  })

  it('turn the wheel, and what is there follows them', () => {
    touch('pointerdown', 10, 100)
    touch('pointerdown', 30, 100, 2)
    touch('pointermove', 10, 80)
    touch('pointermove', 30, 80, 2)
    touch('pointermove', 10, 60)
    // From the middle between them, and 100 pixels there are one notch.
    expect(news()).toEqual([move(2000, 10000), { k: 'wheel', dx: 0, dy: -48 }])
    touch('pointermove', 20, 60)
    expect(news()).toEqual([{ k: 'wheel', dx: -12, dy: 0 }])
  })

  it('move the pointer from where it is, like on a touchpad, and not over the edge', () => {
    touchpad = true
    touch('pointerdown', 10, 10)
    touch('pointermove', 20, 10)
    time += 100_000
    touch('pointermove', 30, 20)
    const about = expect.closeTo(31000, -1) as number
    expect(news()).toEqual([move(about, about)])
    touch('pointerup', 30, 20)
    // Somebody at the other PC has moved it meanwhile.
    pointer = { x: 200, y: 65000 }
    touch('pointerdown', 10, 10)
    touch('pointermove', 20, 10)
    time += 100_000
    touch('pointermove', 10, 30)
    expect(news()).toEqual([move(0, 65535)])
  })

  it.each([
    ['the window loses the focus', () => fireEvent.blur(field)],
    ['the connection breaks', () => ours.letGo()],
    ['somebody leaves', () => ours.end()],
  ])('leave nothing down when %s', (_, happens) => {
    touch('pointerdown', 10, 10)
    touch('pointermove', 30, 10)
    news()
    happens()
    expect(news()).toEqual([button('left', false), release])
    touch('pointermove', 60, 10)
    touch('pointerup', 60, 10)
    expect(news()).toEqual([])
  })

  it.each(['pointercancel', 'lostpointercapture'])('leave nothing down after %s', name => {
    touch('pointerdown', 10, 10)
    touch('pointermove', 30, 10)
    news()
    touch(name, 30, 10)
    expect(news()).toEqual([button('left', false)])
  })

  it('leave nothing down when the mouse loses the picture', () => {
    fireEvent.pointerDown(field, { clientX: 110, clientY: 110, buttons: 1 })
    news()
    fireEvent.lostPointerCapture(field)
    expect(news()).toEqual([release])
    fireEvent.lostPointerCapture(field)
    expect(news()).toEqual([])
  })
})
