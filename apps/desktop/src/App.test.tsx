import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import App from './App'
import { out, pretend, tablet, usual } from './dev/pretend'
import type { Problem, Remote } from './lib/remote'

/** Opens the window on a PC in this state. */
async function show(state: Partial<Remote> = {}) {
  const pc = pretend({ ...usual, ...state })
  const view = render(<App />)
  await screen.findByRole('heading', { level: 1 })
  const asked = (command: string) => pc.calls.filter(([name]) => name === command).map(([, args]) => args)
  return { ...pc, ...view, asked, user: userEvent.setup() }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const title = () => screen.getByRole('heading', { level: 1 })
const list = () => within(screen.getByRole('region', { name: 'Your devices' }))
const rows = () => list().getAllByRole('listitem').map(row => row.textContent)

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
    expect(title()).toHaveTextContent('This PC')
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

describe('This PC', () => {
  it('says its name and that the others can connect', async () => {
    await show()
    const card = within(screen.getByRole('region', { name: 'This PC' }))
    expect(card.getByText('Desk PC')).toBeVisible()
    expect(card.getByRole('status')).toHaveTextContent('Your devices can connect')
    expect(card.queryByRole('button')).toBeNull()
  })

  it('says who is connected and can end it', async () => {
    const { user, asked } = await show({ connected: 'phone' })
    expect(screen.getByText('My phone is connected')).toBeVisible()
    expect(rows()[1]).toBe('My phoneConnected now')
    await user.click(button('End connection'))
    expect(asked('remote_end')).toHaveLength(1)
    expect(await screen.findByText('Your devices can connect')).toBeVisible()
  })

  it('says that programs hear the microphone of the device', async () => {
    await show({ connected: 'phone', microphone: true })
    expect(screen.getByText('My phone is connected, its microphone is on')).toBeVisible()
  })

  it('has words even for a device that is not on the list any more', async () => {
    await show({ connected: 'gone' })
    expect(screen.getByText('A device is connected')).toBeVisible()
  })

  it('says that connections are turned off and allows them again', async () => {
    const { user, asked } = await show({ access: false })
    expect(screen.getByText('Connections are turned off')).toBeVisible()
    await user.click(button('Allow connections'))
    expect(asked('remote_access')).toEqual([{ on: true }])
    expect(await screen.findByText('Your devices can connect')).toBeVisible()
  })

  it('says that there is no internet, but not in the first moments', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const { change } = await show({ online: false })
    expect(screen.getByText('Your devices can connect')).toBeVisible()
    await act(() => vi.advanceTimersByTimeAsync(6500))
    expect(screen.getByText('This PC has no internet connection')).toBeVisible()
    // Whoever answers is there all the same. Silence says nothing now.
    expect([rows()[0], rows()[2]]).toEqual(['Office PCOnlineConnect', 'Living roomLast online yesterdayConnect'])
    await act(() => change({ online: true }))
    expect(screen.getByText('Your devices can connect')).toBeVisible()
    expect(rows()[0]).toBe('Office PCOnlineConnect')
  })

  it('shows what went wrong in the words of the native half', async () => {
    const { user, answers } = await show({ connected: 'phone' })
    answers.remote_end = () => { throw 'NodeDesk is still starting. Try again in a moment.' }
    await user.click(button('End connection'))
    expect(await screen.findByText('NodeDesk is still starting. Try again in a moment.')).toBeVisible()
  })

  it('offers a newer version, which closes the window for a moment', async () => {
    const { user, asked, offer } = await show()
    expect(screen.queryByText(/2\.1\.0/)).toBeNull()
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    expect(screen.getByText('NodeDesk 2.1.0 is ready. It is installed as soon as nobody uses NodeDesk.')).toBeVisible()
    await user.click(button('Update now'))
    expect(asked('update_install')).toHaveLength(1)
    expect(screen.getByText('NodeDesk 2.1.0 is being installed. This window closes and comes back by itself.')).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Update now' })).toBeNull()
    await act(() => offer({ state: 'failed', version: '2.1.0' }))
    expect(screen.getByRole('link', { name: 'Get it from the website' })).toHaveAttribute('href', 'https://berkkarabacak.github.io/nodedesk/')
    await act(() => offer({ state: 'none', version: '' }))
    expect(screen.queryByText(/2\.1\.0/)).toBeNull()
  })

  it('says why a newer version cannot be installed now', async () => {
    const { user, answers, offer } = await show(out())
    answers.update_install = () => Promise.reject('NodeDesk is in use at the moment. Try again when no device is connected.')
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    await user.click(button('Update now'))
    expect(await screen.findByText('NodeDesk is in use at the moment. Try again when no device is connected.')).toBeVisible()
    expect(button('Update now')).toBeEnabled()
  })

  it('says that a newer version could not be installed, until there is something new', async () => {
    const { user, answers, offer } = await show()
    const failed = 'The new version could not be installed. NodeDesk tries again later.'
    answers.update_install = () => { offer({ state: 'none', version: '2.1.0' }); return Promise.reject(failed) }
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    await user.click(button('Update now'))
    expect(await screen.findByText(failed)).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Update now' })).toBeNull()
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    expect(screen.queryByText(failed)).toBeNull()
    expect(button('Update now')).toBeEnabled()
  })

  it('can stay on with a closed lid', async () => {
    const { user, asked, change } = await show({ lidSleeps: true })
    expect(screen.getByText('When you close the lid, this PC sleeps and your devices cannot reach it.')).toBeVisible()
    await user.click(button('Keep it on while plugged in'))
    expect(asked('remote_lid')).toHaveLength(1)
    expect(await screen.findByText(/^This PC now stays on with the lid closed while it is plugged in\. To undo this, open Control Panel/)).toBeVisible()
    // Another program changes it back.
    await act(() => change({ lidSleeps: true }))
    expect(button('Keep it on while plugged in')).toBeEnabled()
  })
})

describe('The other devices', () => {
  it('are listed with what is known about them', async () => {
    await show()
    expect(rows()).toEqual([
      'Office PCOnlineConnect', 'My phoneUsed today', 'Living roomOffline · last online yesterdayConnect', 'Travel laptopConnections are turned off thereConnect',
    ])
    expect(list().getByText('ann@example.com')).toBeVisible()
  })

  it('say at once what they said last, and not as if it were now', async () => {
    const before = usual.devices.map(device => ({ ...device, here: null }))
    const { change } = await show({ devices: before, asking: true })
    const lights = () => list().getAllByRole('listitem').map(row => row.querySelector('[data-light]')?.getAttribute('data-light'))
    expect(rows().slice(0, 3)).toEqual(['Office PCLast online just nowConnect', 'My phoneUsed today', 'Living roomLast online yesterdayConnect'])
    expect(lights()).toEqual(['asking', undefined, 'asking', 'asking'])
    await act(() => change({ asking: false }))
    expect(lights()).toEqual(['before', undefined, undefined, undefined])
    await act(() => change({ devices: usual.devices }))
    expect(lights()).toEqual(['accent', undefined, undefined, undefined])
    await act(() => change({ devices: [{ ...usual.devices[0], here: null, last: null, seen: null }] }))
    expect(rows()).toEqual(['Office PCChecking…Connect'])
  })

  it('are missed kindly while there are none', async () => {
    await show({ devices: [] })
    expect(list().getByText('No other devices yet')).toBeVisible()
    expect(list().getByText('Install NodeDesk on your phone or on another PC and sign in there with the same account.')).toBeVisible()
  })

  it('are looked for only while somebody can see the list', async () => {
    const { user, asked, answers, change } = await show()
    const looking = () => asked('remote_looking').map(({ yes }) => yes)
    await waitFor(() => expect(looking()).toEqual([true]))
    answers['plugin:window|is_minimized'] = () => true
    act(() => void window.dispatchEvent(new Event('blur')))
    await waitFor(() => expect(looking()).toEqual([true, false]))
    answers['plugin:window|is_minimized'] = () => false
    act(() => void window.dispatchEvent(new Event('focus')))
    await waitFor(() => expect(looking()).toEqual([true, false, true]))
    await user.click(button('Settings'))
    await waitFor(() => expect(looking()).toEqual([true, false, true, false]))
    await user.click(button('Back'))
    await waitFor(() => expect(looking()).toHaveLength(5))
    await act(() => change(out()))
    await waitFor(() => expect(looking()).toEqual([true, false, true, false, true, false]))
  })

  it('can be opened if they are PCs, also when they seem to be offline', async () => {
    const { user, asked } = await show()
    expect(screen.queryByRole('button', { name: 'Connect to My phone' })).toBeNull()
    await user.click(button('Connect to Living room'))
    expect(screen.getByText('Connecting to Living room…')).toBeVisible()
    await waitFor(() => expect(asked('computer_connect')).toMatchObject([{ id: 'living' }]))
  })

  it('stand out for a while when they were just added', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const { change } = await show()
    await act(() => change({ devices: [tablet, ...usual.devices] }))
    expect(rows()[4]).toBe('Kitchen tabletAdded just now')
    expect(list().getByRole('status')).toHaveTextContent('Kitchen tablet was added to your devices.')
    await act(() => vi.advanceTimersByTimeAsync(8500))
    expect(rows()[4]).toBe('Kitchen tabletNot used yet')
    expect(list().getByRole('status')).toBeEmptyDOMElement()
    // Somebody removed it on another device and then signed in there again.
    await act(() => change({ devices: usual.devices }))
    await act(() => change({ devices: [tablet, ...usual.devices] }))
    expect(rows()[4]).toBe('Kitchen tabletAdded just now')
  })

  it('keep their places while somebody looks at them', async () => {
    const { user, change } = await show()
    const [office, phone, ...rest] = usual.devices
    await act(() => change({ connected: 'phone', devices: [phone, office, ...rest] }))
    expect(rows().slice(0, 2)).toEqual(['Office PCOnlineConnect', 'My phoneConnected now'])
    await user.click(button('Settings'))
    await user.click(button('Back'))
    expect(rows().slice(0, 2)).toEqual(['My phoneConnected now', 'Office PCOnlineConnect'])
  })

  it('have a name that the person chooses', async () => {
    const { user, asked } = await show()
    await user.click(button('Rename or remove Office PC'))
    const name = () => within(screen.getByRole('dialog')).getByRole('textbox', { name: 'Name on all your devices' })
    await user.clear(name())
    await user.type(name(), '  Work {Enter}')
    expect(asked('device_rename')).toEqual([{ id: 'office', name: 'Work' }])
    expect(await screen.findByText('Work')).toBeVisible()
    expect(screen.queryByRole('dialog')).toBeNull()

    // Nothing to do.
    await user.click(button('Rename or remove Work'))
    await user.click(button('Save'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_rename')).toHaveLength(1)

    await user.click(button('Rename or remove Work'))
    await user.clear(name())
    await user.click(button('Save'))
    expect(asked('device_rename')[1]).toEqual({ id: 'office', name: '' })
    expect(await screen.findByText('DESKTOP-4K7QX')).toBeVisible()
  })

  it('keep what was typed when renaming did not work', async () => {
    const { user, answers } = await show()
    answers.device_rename = () => { throw 'That did not work. Try again in a moment.' }
    await user.click(button('Rename or remove My phone'))
    await user.clear(screen.getByRole('textbox', { name: 'Name on all your devices' }))
    await user.type(screen.getByRole('textbox', { name: 'Name on all your devices' }), 'Mine{Enter}')
    expect(await screen.findByRole('alert')).toHaveTextContent('That did not work. Try again in a moment.')
    expect(screen.getByRole('textbox', { name: 'Name on all your devices' })).toHaveValue('Mine')
    await user.click(button('Cancel'))
    expect(rows()[1]).toBe('My phoneUsed today')
  })

  it('are removed only after a question', async () => {
    const { user, asked, answers } = await show()
    const ask = async () => {
      await user.click(button('Rename or remove My phone'))
      await user.click(button('Remove'))
      return within(screen.getByRole('dialog', { name: 'Remove My phone?' }))
    }
    expect((await ask()).getByText('NodeDesk is signed out there. My phone cannot connect until somebody signs in there again.')).toBeVisible()
    await user.click(button('Keep'))
    expect(asked('device_remove')).toEqual([])

    const remove = answers.device_remove
    answers.device_remove = () => { throw 'This PC has no internet connection.' }
    await ask()
    await user.click(button('Remove'))
    expect(await screen.findByRole('alert')).toHaveTextContent('This PC has no internet connection.')
    answers.device_remove = remove
    await user.click(button('Remove'))
    await waitFor(() => expect(screen.queryByText('My phone')).toBeNull())
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_remove')).toEqual([{ id: 'phone' }, { id: 'phone' }])
    expect(screen.getByRole('heading', { name: 'Your devices' })).toHaveFocus()
  })

  it('stay as they are when somebody cancels a change that is not done yet', async () => {
    const { user, asked, answers } = await show()
    let refuse = (_: string) => {}
    answers.device_rename = answers.device_remove = () => new Promise((_, no) => { refuse = no })
    answers.device_cancel = () => refuse('That did not work. Try again in a moment.')
    await user.click(button('Rename or remove My phone'))
    await user.type(screen.getByRole('textbox', { name: 'Name on all your devices' }), 'Mine{Enter}')
    expect(await screen.findByRole('button', { name: 'Saving…' })).toBeVisible()
    expect(button('Remove')).toBeDisabled()
    await user.click(button('Cancel'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_cancel')).toHaveLength(1)

    await user.click(button('Rename or remove My phone'))
    await user.click(button('Remove'))
    await user.click(button('Remove'))
    expect(await screen.findByRole('button', { name: 'Removing…' })).toBeVisible()
    await user.click(button('Keep'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_cancel')).toHaveLength(2)
    expect(rows()[1]).toBe('My phoneUsed today')

    // Nothing has begun, so there is nothing to stop.
    await user.click(button('Rename or remove My phone'))
    await user.click(button('Cancel'))
    expect(asked('device_cancel')).toHaveLength(2)
  })

  it('take their questions with them when they are removed elsewhere', async () => {
    const { user, change } = await show()
    await user.click(button('Rename or remove My phone'))
    await act(() => change({ devices: [usual.devices[0]] }))
    expect(screen.queryByRole('dialog')).toBeNull()
    await act(() => change({ devices: usual.devices }))
    expect(screen.queryByRole('dialog')).toBeNull()
  })
})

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
    await user.click(await screen.findByRole('button', { name: 'Settings' }))
    await user.click(reaching())
    await user.click(button('Turn on'))
    expect(await screen.findByRole('alert')).toHaveTextContent('Windows did not get your approval, so nothing has changed.')
    await user.click(button('Cancel'))
    expect(reaching()).not.toBeChecked()
  })
})

describe('Signed out from elsewhere', () => {
  it('leaves the screen of another PC and says why', async () => {
    const { user, asked, change } = await show()
    await user.click(button('Connect to Office PC'))
    await waitFor(() => expect(asked('computer_connect')).toHaveLength(1))
    await act(() => change(out('removed')))
    expect(title()).toHaveTextContent('This PC was removed from your devices')
    expect(title()).toHaveFocus()
    await waitFor(() => expect(asked('computer_disconnect')).toHaveLength(1))
    // Nobody is taken back there after signing in again.
    await act(() => change({ account: usual.account, devices: usual.devices }))
    expect(rows()).toHaveLength(4)
  })

  it('does not disturb what needs no account', async () => {
    const { user, change } = await show()
    await user.click(button('Settings'))
    await user.click(button(/^Voice control/))
    await act(() => change(out('ended')))
    expect(title()).toHaveTextContent('Voice control')
    await user.click(button('Back'))
    await user.click(button('Back'))
    expect(title()).toHaveTextContent('Google asks you to sign in again')
  })
})
