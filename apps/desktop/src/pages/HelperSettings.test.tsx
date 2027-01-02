import { screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { button, show } from '../test/show'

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
    expect(document.body.innerHTML).not.toMatch(/right|wrong/)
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
    // The button that was pressed is gone.
    await waitFor(() => expect(screen.getByRole('heading', { level: 1 })).toHaveFocus())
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

  it('works with an AI on a computer that the person rents', async () => {
    const { user, asked } = await open()
    await user.click(screen.getByRole('radio', { name: 'SkyCUA' }))
    const risks = within(screen.getByRole('region', { name: 'Before you turn it on' }))
    for (const risk of [/^It never asks you by itself\. So NodeDesk asks you before/, /go to the computer that you rent from Modal/, /^You rent the computer from Modal/]) {
      expect(risks.getByText(risk)).toBeVisible()
    }
    expect(risks.queryByText(/^It is told to ask you/)).toBeNull()
    expect(screen.getByRole('link', { name: 'Set up the computer' })).toHaveAttribute('href', expect.stringMatching(/docs\/skycua\.md$/))
    expect(risks.getByRole('link', { name: 'Set a monthly limit' })).toHaveAttribute('href', 'https://modal.com/settings/usage')
    await user.type(screen.getByLabelText(/^The address and key of your computer/), 'https://ann.example.com#key')
    await user.click(button('Turn on the helper'))
    await waitFor(() => expect(on()).toBeChecked())
    expect(asked('helper_start')).toEqual([{ key: 'https://ann.example.com#key', model: 'skycua-27b' }])
    await user.click(button('Remove key'))
    expect(screen.getByText(/until you delete it at Modal\./)).toBeVisible()
  })
})
