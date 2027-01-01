import { describe, expect, it } from 'vitest'
import { news } from './words'

describe('browser connection explanations', () => {
  it('explains when browsers are not allowed', () => {
    expect(news({ state: 'ended', why: 'off' }, 'shown', false, 'Office', false)).toBe(
      'This PC does not let browsers in. Turn on Allow control from a browser in NodeDesk on that PC.',
    )
  })

  it('explains an expired temporary entry', () => {
    expect(news({ state: 'ended', why: 'removed' }, 'shown', true, 'Office', false)).toBe('Your hour is over. Sign in again to go on.')
  })

  it('explains the lock screen without offering to unlock it', () => {
    expect(news({ state: 'connected' }, 'locked', true, 'Office', false)).toBe('This PC is locked. A browser cannot unlock it.')
  })

  it('keeps the desktop words for everything else', () => {
    expect(news({ state: 'connecting' }, 'shown', false, 'Office', false)).toBe('Connecting to Office…')
  })
})
