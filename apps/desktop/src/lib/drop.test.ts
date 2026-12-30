import { emit } from '@tauri-apps/api/event'
import { act, renderHook } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { pretend, usual } from '../dev/pretend'
import { goal, useHeld, whose } from './drop'
import type { Device } from './remote'
import { grey, nobody, NONE } from './words'

const [office, phone, living, laptop] = usual.devices
const studio: Device = { ...office, id: 'studio', name: 'Studio' }
const why = (device: Device) => grey(device)

/** The pretended page has a card with this id left of 100. */
function cards(id: string) {
  document.body.innerHTML = `<ul><li data-device="${id}"><p>Name</p></li></ul>`
  document.elementFromPoint = x => (x < 100 ? document.querySelector('p') : document.body)
}
afterEach(() => {
  vi.unstubAllGlobals()
  document.body.innerHTML = ''
  Reflect.deleteProperty(document, 'elementFromPoint')
})

describe('Where files go', () => {
  it('goes to the PC below the pointer, or says why not', () => {
    expect(goal(usual.devices, 'office', why)).toEqual({ to: office })
    expect(goal(usual.devices, 'phone', why)).toEqual({ to: phone })
    for (const device of [living, laptop]) expect(goal(usual.devices, device.id, why)).toEqual({ no: why(device) })
  })

  it('goes to the only device that can take them, and asks when there are several', () => {
    expect(goal([office, living, laptop], null, why)).toEqual({ to: office })
    expect(goal([living, phone], null, why)).toEqual({ to: phone })
    expect(goal(usual.devices, null, why)).toEqual({ ask: true })
    expect(goal([office, studio, phone], null, why)).toEqual({ ask: true })
    // Nobody knows yet whether it is there. Files can wait for it.
    expect(goal([office, { ...studio, here: null }], null, why)).toEqual({ ask: true })
  })

  it('has a reason when they can go nowhere', () => {
    expect(goal([living, laptop], null, why)).toEqual({ no: NONE })
    expect(goal([laptop], null, why)).toEqual({ no: why(laptop) })
    expect(goal([], null, why)).toEqual({ no: `${nobody[0]}.` })
  })

  it('goes beside when the device below the pointer is gone', () => {
    expect(goal([office, living], 'gone', why)).toEqual({ to: office })
  })
})

describe('Files that are held over the window', () => {
  const event = (name: string, x: number, paths?: string[]) => act(() => emit('tauri://drag-' + name, { paths, position: { x, y: 5 } }))

  it('counts the points of the page and not those of the screen', () => {
    cards('office')
    expect([whose({ x: 90, y: 5 }), whose({ x: 150, y: 5 })]).toEqual(['office', null])
    vi.stubGlobal('devicePixelRatio', 2)
    expect([whose({ x: 150, y: 5 }), whose({ x: 210, y: 5 })]).toEqual(['office', null])
  })

  it('says over which device they are, until they are gone or dropped', async () => {
    pretend()
    cards('office')
    const drop = vi.fn()
    const { result } = renderHook(() => useHeld(() => true, drop))
    await event('enter', 50, ['C:\\a.txt'])
    expect(result.current).toEqual({ at: 'office' })
    await event('over', 150)
    expect(result.current).toEqual({ at: null })
    await event('leave', 0)
    expect(result.current).toBeNull()
    expect(drop).not.toHaveBeenCalled()
    await event('enter', 150, ['C:\\a.txt'])
    await event('drop', 50, ['C:\\a.txt'])
    expect(result.current).toBeNull()
    expect(drop).toHaveBeenCalledExactlyOnceWith(['C:\\a.txt'], 'office')
  })

  it('does nothing with a piece of text, or while something else needs an answer', async () => {
    pretend()
    cards('office')
    const drop = vi.fn()
    let welcome = true
    const { result } = renderHook(() => useHeld(() => welcome, drop))
    for (const paths of [[], ['C:\\a.txt']]) {
      await event('enter', 50, paths)
      await event('over', 50)
      expect(result.current).toBeNull()
      await event('drop', 50, paths)
      welcome = false
    }
    expect(drop).not.toHaveBeenCalled()
  })

  it('hears nothing any more after the page is gone', async () => {
    pretend()
    const drop = vi.fn()
    const { unmount } = renderHook(() => useHeld(() => true, drop))
    await event('enter', 50, ['C:\\a.txt'])
    unmount()
    await event('drop', 50, ['C:\\a.txt'])
    expect(drop).not.toHaveBeenCalled()
  })
})
