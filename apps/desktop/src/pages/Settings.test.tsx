import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from '../App'
import { pretend, usual } from '../dev/pretend'
import { button, show, title } from '../test/show'

describe('Settings', () => {
  it('change one thing and leave the rest', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    await user.click(screen.getByRole('switch', { name: 'Start with Windows' }))
    await waitFor(() => expect(screen.getByRole('switch', { name: 'Start with Windows' })).not.toBeChecked())
    await user.click(screen.getByRole('switch', { name: 'Stay awake while plugged in' }))
    await user.click(screen.getByRole('switch', { name: 'Allow connections to this PC' }))
    expect(asked('remote_settings')).toEqual([
      { keepAwake: true, startWithWindows: false }, { keepAwake: false, startWithWindows: false },
    ])
    expect(asked('remote_access')).toEqual([{ on: false }])
  })

  it('sign out after a question that says what it means', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    expect(within(screen.getByRole('region', { name: 'Account' })).getByText('ann@example.com')).toBeVisible()
    await user.click(button('Sign out'))
    const question = within(screen.getByRole('dialog', { name: 'Sign out on this PC?' }))
    expect(question.getByText(/^This PC cannot be controlled and cannot control your other devices until somebody signs in here again\./)).toBeVisible()
    await user.click(question.getByRole('button', { name: 'Stay signed in' }))
    expect(asked('account_sign_out')).toHaveLength(0)
    await user.click(button('Sign out'))
    await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Sign out' }))
    expect(asked('account_sign_out')).toHaveLength(1)
    expect(await screen.findByRole('button', { name: 'Sign in with Google' })).toBeVisible()
    await user.click(button('Settings'))
    expect(screen.queryByRole('region', { name: 'Account' })).toBeNull()
  })

  it('lead to everything else, and the focus goes along', async () => {
    const { user } = await show()
    await user.click(button('Settings'))
    expect(screen.getByRole('heading', { level: 1, name: 'Settings' })).toHaveFocus()
    expect(await screen.findByText('NodeDesk 2.0.0')).toBeVisible()
    expect(screen.getByRole('link', { name: 'source code' })).toHaveAttribute('href', 'https://github.com/berkkarabacak/nodedesk')
    expect(screen.getByRole('link', { name: 'privacy' })).toHaveAttribute('href', 'https://berkkarabacak.github.io/nodedesk/privacy.html')
    for (const page of ['AI helper', 'Voice control', 'Windows Remote Desktop', 'Licences']) {
      await user.click(button(new RegExp(page)))
      expect(screen.getByRole('heading', { level: 1, name: page })).toHaveFocus()
      await user.click(button('Back'))
    }
    await user.click(button('Back'))
    expect(title()).toHaveFocus()
  })

  it('show the licences without marks of a web page', async () => {
    const { user } = await show()
    await user.click(button('Settings'))
    await user.click(button('Licences'))
    expect(screen.getByText(/GNU GENERAL PUBLIC LICENSE/)).toBeVisible()
    expect(document.querySelector('pre')?.textContent).not.toMatch(/\|---|^#|\]\(/m)
  })
})

describe('The helper of this PC', () => {
  const open = async () => {
    const view = await show()
    await view.user.click(button('Settings'))
    await view.user.click(await screen.findByRole('button', { name: /^AI helper ?Off\./ }))
    return { ...view, key: await screen.findByLabelText(/^Your key from Anthropic/) }
  }
  const on = () => screen.getByRole('switch', { name: 'Let my devices use the helper' })

  it('is off until somebody has read what can go wrong and puts in a key that works', async () => {
    const { user, asked, key } = await open()
    const risks = within(screen.getByRole('region', { name: 'Before you turn it on' }))
    for (const risk of [/can make mistakes/, /That is not certain/, /made to trick an AI/, /pictures of the whole screen .* go to Anthropic/, /pay Anthropic/]) {
      expect(risks.getByText(risk)).toBeVisible()
    }
    expect(screen.getByRole('link', { name: 'Make a key' })).toHaveAttribute('href', 'https://platform.claude.com/keys/api-keys')
    expect(risks.getByRole('link', { name: 'Set a monthly limit' })).toHaveAttribute('href', 'https://platform.claude.com/spending/spend-limits')
    expect(key).toHaveAttribute('type', 'password')
    expect(button('Turn on the helper')).toBeDisabled()
    expect(screen.getByRole('radio', { name: /^Claude Opus/ })).toBeChecked()

    await user.type(key, 'wrong')
    await user.click(button('Turn on the helper'))
    expect(button('Checking the key…')).toBeVisible()
    expect(await screen.findByRole('alert')).toHaveTextContent('The AI service does not accept this key.')
    expect(screen.queryByRole('switch')).toBeNull()

    await user.clear(key)
    await user.type(key, 'right')
    await user.click(screen.getByRole('radio', { name: /^Claude Sonnet/ }))
    await user.click(button('Turn on the helper'))
    await waitFor(() => expect(on()).toBeChecked())
    expect(asked('helper_start')[1]).toEqual({ key: 'right', model: 'claude-sonnet-5-6' })
    expect(screen.getByText(/^The helper is on\. Open this PC on your phone/)).toBeVisible()
    expect(screen.queryByRole('alert')).toBeNull()
    expect(screen.queryByLabelText(/^Your key from Anthropic/)).toBeNull()
    await user.click(button('Back'))
    expect(await screen.findByRole('button', { name: /^AI helper ?On\./ })).toBeVisible()
  })

  it('can be turned off, changed and forgotten', async () => {
    const { user, asked, key } = await open()
    await user.type(key, 'right{Enter}')
    await waitFor(() => expect(on()).toBeChecked())
    await user.click(screen.getByRole('radio', { name: /^Claude Haiku/ }))
    await waitFor(() => expect(screen.getByRole('radio', { name: /^Claude Haiku/ })).toBeChecked())
    await user.click(on())
    await waitFor(() => expect(on()).not.toBeChecked())
    expect(asked('helper_settings')).toEqual([{ on: true, model: 'claude-haiku-5-5' }, { on: false, model: 'claude-haiku-5-5' }])
    await user.click(button('Remove key'))
    await user.click(button('Keep'))
    expect(asked('helper_forget')).toEqual([])
    await user.click(button('Remove key'))
    await user.click(button('Remove'))
    expect(await screen.findByLabelText(/^Your key from Anthropic/)).toHaveValue('')
    expect(asked('helper_forget')).toEqual([{ maker: 'anthropic' }])
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('works with other AI services, each with a key and rules of its own', async () => {
    const { user, asked, key } = await open()
    await user.type(key, 'half')
    await user.click(screen.getByRole('radio', { name: 'Google' }))
    // What was meant for one company must not go to another one.
    expect(screen.getByLabelText(/^Your key from Google/)).toHaveValue('')
    expect(screen.getByText(/people at Google may read/)).toBeVisible()
    expect(screen.getByText(/pictures of the whole screen .* go to Google/)).toBeVisible()
    await user.click(screen.getByRole('radio', { name: 'OpenAI' }))
    expect(screen.queryByText(/people at Google may read/)).toBeNull()
    expect(screen.getByRole('link', { name: 'Make a key' })).toHaveAttribute('href', 'https://platform.openai.com/api-keys')
    await user.type(screen.getByLabelText(/^Your key from OpenAI/), 'right')
    await user.click(screen.getByRole('radio', { name: /^GPT-6.1 Terra/ }))
    await user.click(button('Turn on the helper'))
    await waitFor(() => expect(on()).toBeChecked())
    expect(asked('helper_start')).toEqual([{ key: 'right', model: 'gpt-6.1-terra' }])

    // Only looking at another one changes nothing.
    await user.click(screen.getByRole('radio', { name: 'Anthropic' }))
    expect(screen.getByText('At the moment the helper works with OpenAI.')).toBeVisible()
    expect(asked('helper_settings')).toEqual([])
    await user.type(screen.getByLabelText(/^Your key from Anthropic/), 'right{Enter}')
    await waitFor(() => expect(on()).toBeChecked())
    await user.click(screen.getByRole('radio', { name: 'OpenAI' }))
    expect(on()).not.toBeChecked()
    await user.click(on())
    await waitFor(() => expect(on()).toBeChecked())
    expect(asked('helper_settings')).toEqual([{ on: true, model: 'gpt-6.1-terra' }])
  })
})

describe('Programs that run as administrator', () => {
  const reaching = () => screen.getByRole('switch', { name: 'Control programs that run as administrator' })

  it('stay out of reach until somebody has read what that means', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    await user.click(reaching())
    const question = within(screen.getByRole('dialog'))
    expect(question.getByText(/could misuse it to get the same rights/)).toBeVisible()
    await user.click(button('Cancel'))
    expect(asked('admin_change')).toEqual([])
    expect(reaching()).not.toBeChecked()
    await user.click(reaching())
    await user.click(button('Turn on'))
    await waitFor(() => expect(reaching()).toBeChecked())
    expect(screen.queryByRole('dialog')).toBeNull()
    await user.click(reaching())
    await waitFor(() => expect(reaching()).not.toBeChecked())
    expect(asked('admin_change')).toEqual([{ on: true }, { on: false }])
  })

  it('stay out of reach without the approval of Windows', async () => {
    pretend(usual, undefined, null, true)
    render(<App />)
    const user = userEvent.setup()
    await screen.findByRole('heading', { level: 1 })
    await user.click(button('Settings'))
    await user.click(reaching())
    await user.click(button('Turn on'))
    expect(await screen.findByRole('alert')).toHaveTextContent('Windows did not get your approval, so nothing has changed.')
    await user.click(button('Cancel'))
    expect(reaching()).not.toBeChecked()
  })
})
