import { act, renderHook } from '@testing-library/react'
import type { MouseEvent } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useFullScreen } from './fullscreen'

let filled: Element | null
const lock = vi.fn(() => Promise.resolve()), unlock = vi.fn()
const part = { current: document.createElement('div') }

beforeEach(() => {
  filled = null
  lock.mockClear()
  unlock.mockClear()
  const change = async (element: Element | null) => {
    filled = element
    document.dispatchEvent(new Event('fullscreenchange'))
  }
  Object.defineProperty(document, 'fullscreenElement', { configurable: true, get: () => filled })
  Object.defineProperty(navigator, 'keyboard', { configurable: true, value: { lock, unlock } })
  Element.prototype.requestFullscreen = function () { return change(this) }
  document.exitFullscreen = () => change(null)
})
afterEach(() => {
  for (const [thing, name] of [[document, 'fullscreenElement'], [navigator, 'keyboard']] as const) Reflect.deleteProperty(thing, name)
})

const begin = (keys: boolean) => renderHook(({ some = true, keys }: { some?: boolean; keys: boolean }) => useFullScreen(part, some, keys), { initialProps: { keys } as { some?: boolean; keys: boolean } })
const press = { nativeEvent: {} } as MouseEvent

it('takes the Windows key and Alt+Tab in full screen, and gives them back', async () => {
  const { result } = begin(true)
  expect(lock).not.toHaveBeenCalled()
  await act(async () => result.current.toggle(press))
  expect(result.current.full).toBe(true)
  expect(lock).toHaveBeenCalledTimes(1)
  expect(result.current.whole()).toBe(true)
  await act(async () => result.current.toggle(press))
  expect(result.current.full).toBe(false)
  expect(unlock).toHaveBeenCalled()
  expect(result.current.whole()).toBe(false)
})

it('leaves them to this PC if somebody wants that', async () => {
  const { result, rerender } = begin(false)
  await act(async () => result.current.toggle(press))
  expect(result.current.full).toBe(true)
  expect(lock).not.toHaveBeenCalled()
  expect(result.current.whole()).toBe(false)
  await act(async () => rerender({ keys: true }))
  expect(result.current.whole()).toBe(true)
  await act(async () => rerender({ keys: false }))
  expect(result.current.whole()).toBe(false)
  expect(unlock).toHaveBeenCalled()
})

it('ends full screen when nothing is left to show', async () => {
  const { result, rerender } = begin(true)
  await act(async () => result.current.toggle(press))
  await act(async () => rerender({ some: false, keys: false }))
  expect(filled).toBeNull()
  expect(result.current.full).toBe(false)
})

it('ends full screen when the page is left', async () => {
  const { result, unmount } = begin(true)
  await act(async () => result.current.toggle(press))
  unmount()
  expect(filled).toBeNull()
  expect(unlock).toHaveBeenCalled()
})
