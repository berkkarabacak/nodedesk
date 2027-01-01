import { beforeEach, describe, expect, it, vi } from 'vitest'
import { chooseMicrophone, chooseMicrophoneDefault, chosen, microphoneDefault, microphoneStarts, onChoice } from './devices'

beforeEach(() => localStorage.clear())

describe('The microphone choices', () => {
  it('are on by default, with an off choice for one PC and for every new PC', () => {
    expect(microphoneDefault()).toBe(true)
    expect(microphoneStarts('office')).toBe(true)
    chooseMicrophone('office', false)
    expect(microphoneStarts('office')).toBe(false)
    expect(microphoneStarts('studio')).toBe(true)
    expect(localStorage.getItem('microphoneOff.office')).toBe('off')
    chooseMicrophone('office', true)
    expect(microphoneStarts('office')).toBe(true)
    expect(localStorage.getItem('microphoneOff.office')).toBeNull()
    chooseMicrophoneDefault(false)
    expect(microphoneDefault()).toBe(false)
    expect(microphoneStarts('studio')).toBe(false)
    chooseMicrophoneDefault(true)
    expect(microphoneDefault()).toBe(true)
    expect(microphoneStarts('studio')).toBe(true)
  })

  it('change in every window when another window saves them', () => {
    localStorage.setItem('microphone', 'before')
    expect(chosen('microphone')).toBe('before')
    localStorage.setItem('microphone', 'later')
    expect(chosen('microphone')).toBe('later')
    const tell = vi.fn()
    const stop = onChoice(tell)
    const save = (key: string, value: string | null) => {
      if (value === null) localStorage.removeItem(key)
      else localStorage.setItem(key, value)
      window.dispatchEvent(new StorageEvent('storage', { key, newValue: value }))
    }
    save('microphoneOff.office', 'off')
    expect(microphoneStarts('office')).toBe(false)
    expect(microphoneStarts('studio')).toBe(true)
    save('microphoneOff.office', null)
    expect(microphoneStarts('office')).toBe(true)
    save('microphoneDefault', 'off')
    expect(microphoneDefault()).toBe(false)
    save('microphone', 'headset')
    expect(chosen('microphone')).toBe('headset')
    expect(tell).toHaveBeenCalledTimes(4)
    stop()
  })
})
