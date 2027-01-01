import { beforeEach, describe, expect, it } from 'vitest'
import { news as desktopNews } from '@desktop/lib/words'
import { news } from './words'

describe('browser connection explanations', () => {
  beforeEach(() => {
    news({ state: 'connecting' }, 'shown', false, 'Office', false)
  })

  it('explains when browsers are not allowed', () => {
    expect(news({ state: 'ended', why: 'off' }, 'shown', false, 'Office', false)).toBe(
      'This PC does not let browsers in. Turn on Allow control from a browser in NodeDesk on that PC.',
    )
  })

  it('uses the ordinary off explanation after an established session', () => {
    news({ state: 'connected' }, 'shown', false, 'Office', false)
    const link = { state: 'ended', why: 'off' } as const
    expect(news(link, 'shown', false, 'Office', false)).toBe(desktopNews(link, 'shown', false, 'Office', false))
  })

  it('explains an expired temporary entry', () => {
    expect(news({ state: 'ended', why: 'removed' }, 'shown', true, 'Office', false)).toBe('Your hour is over. Sign in again to go on.')
  })

  it('explains the lock screen without offering to unlock it', () => {
    expect(news({ state: 'connected' }, 'locked', true, 'Office', false)).toBe('This PC is locked. A browser cannot unlock it.')
  })

  it('shows the disconnect reason instead of a retained lock screen', () => {
    const link = { state: 'ended', why: 'replaced' } as const
    expect(news(link, 'locked', true, 'Office', false)).toBe(desktopNews(link, 'locked', true, 'Office', false))
  })

  it('keeps the desktop words for everything else', () => {
    expect(news({ state: 'connecting' }, 'shown', false, 'Office', false)).toBe('Connecting to Office…')
  })
})
