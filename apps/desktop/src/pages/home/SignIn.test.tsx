import { act, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import App from '../../App'
import { out, pretend, usual } from '../../dev/pretend'
import type { Problem } from '../../lib/remote'
import { button, rows, show, title } from '../../test/show'

const steps = () => screen.getAllByRole('listitem').map(step => step.textContent)

describe('Signing in', () => {
  it('shows both steps, and the first one is here', async () => {
    const { change } = await show(out())
    expect(screen.getByText('Sign in with the same Google account on all your devices. They find each other by themselves.')).toBeVisible()
    const other = '2Your phone or another PCOpen berkkarabacak.github.io/nodedesk there and sign in too.Copy the link'
    expect(steps()).toEqual(['1This PCSign in here. Your browser opens for it.Sign in with Google', other])
    // The browser is open already, so nothing says that it will open.
    await act(() => change({ account: { state: 'opening', email: null, problem: null } }))
    expect(steps()).toEqual(['1This PCShow the page againCancel', other])
    await act(() => change(out('unavailable')))
    expect(steps()).toEqual(['1This PCGet the newest NodeDeskTry again', other])
  })

  it('keeps the line about a new version above the steps', async () => {
    const { offer } = await show(out())
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    const line = screen.getByText(/NodeDesk 2.1.0 is ready/)
    expect(line.compareDocumentPosition(screen.getByRole('list')) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  })

  it('is one button, and the browser does the rest', async () => {
    const { user, asked, change } = await show(out())
    expect(title()).toHaveTextContent('See and control your PCs from anywhere')
    expect(screen.getByText('NodeDesk sees only your e-mail address, its own list of your devices and your NodeDesk settings. Nothing else in your Google account.')).toBeVisible()
    await user.click(button('Sign in with Google'))
    expect(asked('account_sign_in')).toHaveLength(1)
    expect(title()).toHaveTextContent('Continue in your browser')
    expect(title()).toHaveFocus()
    await user.click(button('Show the page again'))
    expect(asked('account_sign_in')).toHaveLength(2)
    await act(() => change({ account: usual.account, devices: usual.devices }))
    expect(title()).toHaveTextContent('Computers')
    expect(title()).toHaveFocus()
    expect(rows()).toEqual(['Office PCOnline'])
    // They were there before.
    expect(screen.queryByText(/was added to your devices/)).toBeNull()
  })

  it('can be cancelled', async () => {
    const { user, asked } = await show(out())
    await user.click(button('Sign in with Google'))
    await user.click(button('Cancel'))
    expect(asked('account_cancel')).toHaveLength(1)
    expect(title()).toHaveTextContent('See and control your PCs from anywhere')
    expect(button('Sign in with Google')).toBeEnabled()
  })

  it('does not take the second click of a double click for the next button', async () => {
    const { user, asked } = await show(out())
    await user.click(button('Sign in with Google'))
    fireEvent.click(button('Show the page again'), { detail: 2 })
    fireEvent.click(button('Cancel'), { detail: 2 })
    expect(asked('account_sign_in')).toHaveLength(1)
    expect(asked('account_cancel')).toHaveLength(0)
  })

  it('says what happened, in the right tone', async () => {
    const { change } = await show(out('removed'))
    const tones: [Problem, string, string][] = [
      ['removed', 'This PC was removed from your devices', ''], ['ended', 'Google asks you to sign in again', ''],
      ['cancelled', 'You are not signed in yet', ''], ['noInternet', 'This PC has no internet connection', 'text-warn'],
      ['full', 'Your Google account has no space left', 'text-warn'], ['failed', 'Signing in did not work', 'text-fail'],
    ]
    for (const [problem, words, colour] of tones) {
      await act(() => change(out(problem)))
      expect(title()).toHaveTextContent(words)
      expect(title()).toHaveFocus()
      expect(title().className.match(/text-(warn|fail)/)?.[0] ?? '').toBe(colour)
      expect(button('Sign in with Google')).toBeEnabled()
    }
  })

  it('leads to a newer version when this one cannot do it', async () => {
    const { user, asked } = await show(out('unavailable'))
    expect(screen.getByRole('link', { name: 'Get the newest NodeDesk' })).toHaveAttribute('href', 'https://berkkarabacak.github.io/nodedesk/')
    await user.click(button('Try again'))
    expect(asked('account_sign_in')).toHaveLength(1)
  })

  it('shows what went wrong in the words of the native half', async () => {
    const { user, answers } = await show(out())
    answers.account_sign_in = () => { throw 'Windows could not open your browser.' }
    await user.click(button('Sign in with Google'))
    expect(await screen.findByRole('alert')).toHaveTextContent('Windows could not open your browser.')
    expect(button('Sign in with Google')).not.toHaveAttribute('aria-disabled')
  })

  it('is not offered before it is known whether it is needed', async () => {
    pretend().answers.remote_status = () => new Promise(() => {})
    render(<App />)
    await act(async () => {})
    expect(screen.getByRole('status')).toHaveTextContent('NodeDesk is starting…')
    expect(screen.queryByRole('button', { name: 'Sign in with Google' })).toBeNull()
  })
})

describe('No other devices', () => {
  it('says what to do and what happens then', async () => {
    const { change } = await show({ devices: [] })
    expect(steps()).toEqual([
      '1Install NodeDesk on your phone or on another PCOpen berkkarabacak.github.io/nodedesk there.Copy the link',
      '2Sign in there with the same accountann@example.com',
    ])
    expect(screen.getByText('The other device appears here by itself.')).toBeVisible()
    await act(() => change({ devices: usual.devices }))
    expect(screen.queryByText('No other devices yet')).toBeNull()
    expect(rows()).toEqual(['Office PCOnline'])
  })
})

describe('The link for the other device', () => {
  const real = navigator
  afterEach(() => void vi.stubGlobal('navigator', real))

  it.each([['at the first start', out()], ['without other devices', { devices: [] }]])('can be copied %s', async (_, state) => {
    await show(state)
    // The time stands still, so a slow PC sees "Copied" too.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const write = vi.fn(async () => {})
    vi.stubGlobal('navigator', Object.create(navigator, { clipboard: { value: { writeText: write } } }))
    button('Copy the link').focus()
    await act(async () => void fireEvent.click(button('Copy the link')))
    expect(write.mock.calls).toEqual([['https://berkkarabacak.github.io/nodedesk/']])
    expect(button('Copied')).toHaveFocus()
    expect(screen.getAllByRole('status').map(place => place.textContent)).toContain('Copied')
    act(() => void vi.advanceTimersByTime(2000))
    expect(button('Copy the link')).toHaveFocus()
    expect(screen.getAllByRole('status').map(place => place.textContent)).not.toContain('Copied')
  })

  it('is marked when Windows does not let the page copy it', async () => {
    const { user } = await show(out())
    vi.stubGlobal('navigator', Object.create(navigator, { clipboard: { value: { writeText: async () => { throw new Error('no') } } } }))
    await user.click(button('Copy the link'))
    expect(await screen.findByText('The link could not be copied. Press Ctrl+C to copy the address.')).toBeVisible()
    expect(String(getSelection())).toBe('berkkarabacak.github.io/nodedesk')
    expect(button('Copy the link')).toBeVisible()
  })
})
