import { act, fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import App from '../../App'
import { out, pretend, usual } from '../../dev/pretend'
import type { Problem } from '../../lib/remote'
import { button, rows, show, title } from '../../test/show'

describe('Signing in', () => {
  it('is one button, and the browser does the rest', async () => {
    const { user, asked, change } = await show(out())
    expect(title()).toHaveTextContent('See and control your PCs from anywhere')
    expect(screen.getByText('NodeDesk sees only your e-mail address and its own list of your devices. Nothing else in your Google account.')).toBeVisible()
    await user.click(button('Sign in with Google'))
    expect(asked('account_sign_in')).toHaveLength(1)
    expect(title()).toHaveTextContent('Continue in your browser')
    expect(title()).toHaveFocus()
    await user.click(button('Show the page again'))
    expect(asked('account_sign_in')).toHaveLength(2)
    await act(() => change({ account: usual.account, devices: usual.devices }))
    expect(title()).toHaveTextContent('Your devices')
    expect(title()).toHaveFocus()
    expect(rows()).toHaveLength(4)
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
