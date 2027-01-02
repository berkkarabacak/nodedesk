import { emit } from '@tauri-apps/api/event'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import type { UserEvent } from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import App from './App'
import { out, pretend, tablet, usual } from './dev/pretend'
import { button, list, rows, show, title, sendTo } from './test/show'

const here = () => within(screen.getByRole('region', { name: 'This PC' }))
const reach = () => here().getByRole('switch', { name: 'Allow connections to this PC' })
const more = async (user: UserEvent, name: string, what: 'Rename' | 'Remove') => {
  await user.click(button(`More for ${name}`))
  await user.click(screen.getByRole('menuitem', { name: what }))
}

describe('This PC', () => {
  it('says its name and that the others can connect', async () => {
    await show()
    expect(here().getByRole('status')).toHaveTextContent('Your devices see it as “Desk PC”.')
    expect(here().getByText('Your devices can connect')).toBeVisible()
    expect(reach()).toBeChecked()
    // Nothing here needs an answer.
    expect(here().queryAllByRole('button')).toEqual([])
  })

  it('says where received files are and opens the folder', async () => {
    const { user, asked, answers } = await show({ access: false })
    const files = within(screen.getByRole('region', { name: 'Sent and received' }))
    expect(files.getByText('Files you receive are in Downloads.')).toBeVisible()
    await user.click(button('Open Downloads'))
    expect(asked('files_open')).toEqual([{ id: null }])
    answers.files_open = () => { throw 'Windows could not open the folder.' }
    await user.click(button('Open Downloads'))
    expect(await files.findByText('Windows could not open the folder.')).toBeVisible()
  })

  it('says who is connected and can end it', async () => {
    const { user, asked } = await show({ connected: ['phone'] })
    expect(here().getByText('My phone is connected to this PC')).toBeVisible()
    expect(here().getByText('It sees this screen and can use the pointer and the keyboard.')).toBeVisible()
    expect(rows()[1]).toBe('My phoneConnected to this PC now')
    await user.click(button('End connection'))
    expect(asked('remote_end')).toHaveLength(1)
    expect(await screen.findByText('Your devices can connect')).toBeVisible()
  })

  it('says that programs hear the microphone of the device', async () => {
    await show({ connected: ['phone'], microphone: 'phone' })
    expect(screen.getByText('My phone is connected to this PC, its microphone is on')).toBeVisible()
  })

  it('shows several devices and lets one of them go', async () => {
    const { user, asked } = await show({ connected: ['phone', 'office'], microphone: 'phone' })
    expect(here().getByText('My phone and Office PC are connected to this PC')).toBeVisible()
    expect(here().getByText('Programs on this PC hear the microphone of My phone.')).toBeVisible()
    expect(screen.queryByRole('button', { name: 'End connection' })).toBeNull()
    await user.click(button('Disconnect'))
    expect(screen.getAllByRole('menuitem').map(line => line.textContent)).toEqual(['Disconnect My phone', 'Disconnect Office PC', 'Disconnect all'])
    await user.click(screen.getByRole('menuitem', { name: 'Disconnect My phone' }))
    expect(asked('remote_end')).toEqual([{ device: 'phone' }])
    expect(await here().findByText('Office PC is connected to this PC')).toBeVisible()
    expect(here().getByText('It sees this screen and can use the pointer and the keyboard.')).toBeVisible()
  })

  it('lets all devices go at once', async () => {
    const { user, asked } = await show({ connected: ['phone', 'office', 'laptop'] })
    expect(here().getByText('3 devices are connected to this PC')).toBeVisible()
    await user.click(button('Disconnect'))
    await user.click(screen.getByRole('menuitem', { name: 'Disconnect all' }))
    expect(asked('remote_end')).toEqual([{ device: null }])
    expect(await screen.findByText('Your devices can connect')).toBeVisible()
  })

  it('has words even for a device that is not on the list any more', async () => {
    await show({ connected: ['gone'] })
    expect(screen.getByText('A device is connected to this PC')).toBeVisible()
  })

  it('names a browser that is connected, and can end it', async () => {
    const { user, asked } = await show({ connected: ['b'], browsers: true, visitors: [{ id: 'b', name: 'Browser on Windows', until: 9 }] })
    expect(screen.getByText('Browser on Windows is connected to this PC')).toBeVisible()
    await user.click(button('End connection'))
    expect(asked('remote_end')).toHaveLength(1)
  })

  it('can turn connections off and allow them again', async () => {
    const { user, asked } = await show()
    await user.click(reach())
    expect(await screen.findByText('Connections are off')).toBeVisible()
    expect(screen.getByText('No device can connect to this PC or send files to it.')).toBeVisible()
    expect(reach()).not.toBeChecked()
    await user.click(screen.getByText('Connections are off'))
    expect(asked('remote_access')).toEqual([{ on: false }, { on: true }])
    expect(await screen.findByText('Your devices can connect')).toBeVisible()
  })

  it('says that there is no internet, but not in the first moments', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const { change } = await show({ online: false })
    expect(screen.getByText('Your devices can connect')).toBeVisible()
    await act(() => vi.advanceTimersByTimeAsync(6500))
    expect(screen.getByText('This PC has no internet connection. Your devices can connect again as soon as it is back.')).toBeVisible()
    expect(here().getByText('No internet connection')).toBeVisible()
    // Whoever answers is there all the same. Silence says nothing now.
    expect([rows()[0], rows()[2]]).toEqual(['Office PCOnline', 'Living roomLast online yesterday'])
    // Nobody could connect then either.
    await act(() => change({ access: false }))
    expect(screen.getByText('This PC has no internet connection.')).toBeVisible()
    await act(() => change({ online: true, access: true }))
    expect(screen.getByText('Your devices can connect')).toBeVisible()
    expect(rows()[0]).toBe('Office PCOnline')
  })

  it('shows what went wrong in the words of the native half', async () => {
    const { user, answers } = await show({ connected: ['phone'] })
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
    expect(await screen.findByText('When you close the lid, this PC sleeps and your devices cannot reach it.')).toBeVisible()
    await user.click(button('Keep it on while plugged in'))
    expect(asked('remote_lid')).toHaveLength(1)
    expect(await screen.findByText(/^This PC now stays on with the lid closed while it is plugged in\. To undo this, open Control Panel/)).toBeVisible()
    // Another program changes it back.
    await act(() => change({ lidSleeps: true }))
    expect(button('Keep it on while plugged in')).toBeEnabled()
  })

  it('does not speak of the lid again after somebody closed that line', async () => {
    const { user, asked } = await show({ lidSleeps: true })
    await screen.findByText(/^When you close the lid/)
    await user.click(button('Dismiss'))
    expect(asked('choices_change')).toEqual([{ patch: { lidRead: true } }])
    await waitFor(() => expect(screen.queryByText(/^When you close the lid/)).toBeNull())
    await user.click(button('Settings'))
    const before = asked('choices_status').length
    await user.click(button('Back'))
    // The line about the lid and the files both ask.
    await waitFor(() => expect(asked('choices_status').length).toBeGreaterThan(before))
    expect(screen.queryByText(/^When you close the lid/)).toBeNull()
  })

  it('has no cross at the line about the lid when it would be forgotten', async () => {
    pretend({ ...usual, lidSleeps: true }).answers.choices_status = () => { throw 'unknown' }
    render(<App />)
    expect(await screen.findByText(/^When you close the lid/)).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull()
  })

  it('has one line for news, and the most important comes first', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const { user, change, offer } = await show({ lidSleeps: true })
    const lid = /^When you close the lid/, ready = /^NodeDesk 2\.1\.0 is ready/, internet = /^This PC has no internet/, grey = 'Living room is not there at the moment.'
    const said = () => [lid, ready, internet, grey].filter(words => screen.queryByText(words))
    await screen.findByText(lid)
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    expect(said()).toEqual([ready])
    await sendTo(user, 'Living room')
    expect(said()).toEqual([grey])
    await user.click(button('Dismiss'))
    expect(said()).toEqual([ready])
    await act(() => change({ online: false }))
    await act(() => vi.advanceTimersByTimeAsync(6500))
    expect(said()).toEqual([internet])
  })

  it('offers once to let programs here hear the phone', async () => {
    const { user, asked } = await show()
    expect(await screen.findByText(/^Programs on this PC cannot hear your phone yet/)).toBeVisible()
    await user.click(button('Set it up'))
    expect(asked('cable_set_up')).toHaveLength(1)
    expect(await screen.findByText('Programs on this PC can hear your phone now.')).toBeVisible()
    await user.click(button('Dismiss'))
    expect(screen.queryByText(/^Programs on this PC/)).toBeNull()
  })

  it('does not offer it again after somebody closed that line, and says why it did not work', async () => {
    const { user, asked, answers } = await show()
    answers.cable_set_up = () => { throw 'Windows did not get your approval, so nothing has changed.' }
    await user.click(await screen.findByRole('button', { name: 'Set it up' }))
    expect(await screen.findByText('Windows did not get your approval, so nothing has changed.')).toBeVisible()
    await user.click(button('Dismiss'))
    expect(asked('choices_change')).toEqual([{ patch: { hearRead: true } }])
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Set it up' })).toBeNull())
  })

  it('lets devices use programs that run as administrator by itself, once somebody has the window in front', async () => {
    const front = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
    const { calls, answers } = pretend()
    const asked = (what: string) => calls.filter(([name]) => name === what).length
    answers.admin_first = () => 'both'
    vi.useFakeTimers({ shouldAdvanceTime: true })
    render(<App />)
    await screen.findByText('Office PC')
    expect(asked('admin_first')).toBe(0)
    front.mockReturnValue(true)
    await act(async () => void window.dispatchEvent(new Event('focus')))
    expect(await screen.findByText(/^Windows asks for your approval/)).toBeVisible()
    expect(asked('admin_all')).toBe(0)
    await act(() => vi.advanceTimersByTimeAsync(1600))
    expect(calls).toContainEqual(['admin_all', { both: true }])
    expect(screen.queryByText(/^Windows asks for your approval/)).toBeNull()
    await act(async () => void window.dispatchEvent(new Event('focus')))
    expect(asked('admin_first')).toBe(1)
    front.mockRestore()
  })

  it('says where to turn that on after somebody refused it', async () => {
    const front = vi.spyOn(document, 'hasFocus').mockReturnValue(true)
    const { answers, calls } = pretend()
    answers.admin_first = () => 'lock'
    answers.admin_all = () => { throw 'Windows did not get your approval, so nothing has changed.' }
    vi.useFakeTimers({ shouldAdvanceTime: true })
    render(<App />)
    expect(await screen.findByText(/^Windows asks for your approval/)).not.toHaveTextContent('administrator')
    await act(() => vi.advanceTimersByTimeAsync(1600))
    expect(calls).toContainEqual(['admin_all', { both: false }])
    expect(screen.getByText(/You can turn that on in the settings/)).toBeVisible()
    fireEvent.click(button('Dismiss'))
    expect(screen.queryByText(/You can turn that on in the settings/)).toBeNull()
    front.mockRestore()
  })

  it('offers nothing where it cannot be done, or where nobody has a phone', async () => {
    pretend().answers.cable_status = () => 'none'
    const { container } = render(<App />)
    await screen.findByText('Office PC')
    expect(container.querySelector('#news')).toBeEmptyDOMElement()
  })

  it('has a place for news before there is any, so that a screen reader reads it out', async () => {
    const { offer, container } = await show({ devices: usual.devices.filter(({ platform }) => platform !== 'android') })
    const place = container.querySelector('#news')!
    expect(place).toHaveAttribute('role', 'status')
    expect(place).toBeEmptyDOMElement()
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    expect(container.querySelector('#news')).toBe(place)
    expect(place).toHaveTextContent('NodeDesk 2.1.0 is ready.')
  })

  it('does not lose the focus when the button that was pressed goes away', async () => {
    const { user, offer } = await show({ lidSleeps: true, connected: ['phone'] })
    const press = async (name: string) => {
      act(() => button(name).focus())
      await user.keyboard('{Enter}')
      await waitFor(() => expect(title()).toHaveFocus())
    }
    await screen.findByText(/^When you close the lid/)
    await press('Keep it on while plugged in')
    await press('Dismiss')
    await act(() => offer({ state: 'ready', version: '2.1.0' }))
    await press('Update now')
    await press('End connection')
  })
})

describe('The other devices', () => {
  it('are listed with what is known about them', async () => {
    await show()
    expect(rows()).toEqual([
      'Office PCOnline', 'My phoneUsed today', 'Living roomOffline · last online yesterday',
      'Travel laptopConnections are turned off there',
    ])
    expect(button('Your account')).toHaveTextContent('A')
  })

  it('say at once what they said last, and not as if it were now', async () => {
    const before = usual.devices.map(device => ({ ...device, here: null }))
    const { change } = await show({ devices: before, asking: true })
    const lights = () => list().getAllByRole('listitem').map(row => row.querySelector('[data-light]')?.getAttribute('data-light'))
    expect(rows().slice(0, 3)).toEqual([
      'Office PCLast online just now', 'My phoneUsed today', 'Living roomLast online yesterday',
    ])
    expect(lights()).toEqual(['asking', undefined, 'asking', 'asking'])
    await act(() => change({ asking: false }))
    expect(lights()).toEqual(['ring', undefined, 'ring', 'ring'])
    await act(() => change({ devices: usual.devices }))
    expect(lights()).toEqual(['on', undefined, 'ring', 'warn'])
    await act(() => change({ devices: [{ ...usual.devices[0], here: null, last: null, seen: null }] }))
    expect(rows()).toEqual(['Office PCChecking…'])
  })

  it('are missed kindly while there are none', async () => {
    await show({ devices: [] })
    expect(screen.getByText('No other devices yet')).toBeVisible()
    expect(screen.getByText('ann@example.com')).toBeVisible()
    expect(screen.getByText('Install NodeDesk on your phone or on another PC')).toBeVisible()
    expect(screen.getByText('Sign in there with the same account')).toBeVisible()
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
    const [office, phone, living, laptop] = usual.devices
    await act(() => change({ connected: ['living'], devices: [living, phone, office, laptop] }))
    await act(() => change({ connected: [] }))
    const names = () => rows().map(row => usual.devices.find(({ name }) => row?.startsWith(name))?.id)
    expect(names()).toEqual(['office', 'phone', 'living', 'laptop'])
    await user.click(button('Settings'))
    await user.click(button('Back'))
    expect(names()).toEqual(['office', 'living', 'phone', 'laptop'])
  })

  it('have a name that the person chooses', async () => {
    const { user, asked } = await show()
    await more(user, 'Office PC', 'Rename')
    const name = () => within(screen.getByRole('dialog', { name: 'Rename Office PC' })).getByRole('textbox', { name: 'Name on all your devices' })
    await user.clear(name())
    await user.type(name(), '  Work {Enter}')
    expect(asked('device_rename')).toEqual([{ id: 'office', name: 'Work' }])
    expect(await screen.findByText('Work')).toBeVisible()
    expect(screen.queryByRole('dialog')).toBeNull()

    // Nothing to do.
    await more(user, 'Work', 'Rename')
    await user.click(button('Save'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_rename')).toHaveLength(1)

    await more(user, 'Work', 'Rename')
    await user.clear(screen.getByRole('textbox'))
    await user.click(button('Save'))
    expect(asked('device_rename')[1]).toEqual({ id: 'office', name: '' })
    expect(await screen.findByText('DESKTOP-4K7QX')).toBeVisible()
  })

  it('keep what was typed when renaming did not work', async () => {
    const { user, answers } = await show()
    answers.device_rename = () => { throw 'That did not work. Try again in a moment.' }
    await more(user, 'My phone', 'Rename')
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
      await more(user, 'My phone', 'Remove')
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
    expect(title()).toHaveFocus()
  })

  it('stay as they are when somebody cancels a change that is not done yet', async () => {
    const { user, asked, answers } = await show()
    let refuse = (_: string) => {}
    answers.device_rename = answers.device_remove = () => new Promise((_, no) => { refuse = no })
    answers.device_cancel = () => refuse('That did not work. Try again in a moment.')
    await more(user, 'My phone', 'Rename')
    await user.type(screen.getByRole('textbox', { name: 'Name on all your devices' }), 'Mine{Enter}')
    expect(await screen.findByRole('button', { name: 'Saving…' })).toBeVisible()
    await user.click(button('Cancel'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_cancel')).toHaveLength(1)

    await more(user, 'My phone', 'Remove')
    await user.click(button('Remove'))
    expect(await screen.findByRole('button', { name: 'Removing…' })).toBeVisible()
    await user.click(button('Keep'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('device_cancel')).toHaveLength(2)
    expect(rows()[1]).toBe('My phoneUsed today')

    // Nothing has begun, so there is nothing to stop.
    await more(user, 'My phone', 'Rename')
    await user.click(button('Cancel'))
    expect(asked('device_cancel')).toHaveLength(2)
  })

  it('take their questions with them when they are removed elsewhere', async () => {
    const { user, change } = await show()
    await more(user, 'My phone', 'Rename')
    await act(() => change({ devices: [usual.devices[0]] }))
    expect(screen.queryByRole('dialog')).toBeNull()
    await act(() => change({ devices: usual.devices }))
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('open their menu with a right-click too, and get the focus back', async () => {
    const { user } = await show()
    await user.pointer({ keys: '[MouseRight]', target: screen.getByText('Office PC') })
    expect(within(screen.getByRole('menu', { name: 'More for Office PC' })).getAllByRole('menuitem').map(one => one.textContent)).toEqual(['Send files', 'Show folders', 'Rename', 'Remove'])
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('menu')).toBeNull()
    await user.click(button('More for Office PC'))
    await user.keyboard('{Escape}')
    expect(button('More for Office PC')).toHaveFocus()
    await user.keyboard('{Enter}{ArrowDown}{ArrowDown}{Enter}')
    expect(screen.getByRole('dialog', { name: 'Rename Office PC' })).toBeVisible()
  })

  it('are reached with the arrows', async () => {
    const { user } = await show()
    // Two stand beside each other. The browser of the tests does not know where anything is.
    for (const [n, card] of list().getAllByRole('listitem').entries()) {
      card.getBoundingClientRect = () => new DOMRect((n % 2) * 100, Math.floor(n / 2) * 100, 90, 90)
    }
    act(() => button('Connect to Office PC').focus())
    await user.keyboard('{ArrowDown}')
    expect(button('Connect to Living room')).toHaveFocus()
    await user.keyboard('{ArrowRight}')
    expect(button('Connect to Travel laptop')).toHaveFocus()
    // Nobody connects to a phone, but it takes files.
    await user.keyboard('{ArrowUp}')
    expect(button('Send files to My phone')).toHaveFocus()
    await user.keyboard('{ArrowLeft}')
    expect(button('Connect to Office PC')).toHaveFocus()
    await user.keyboard('{ArrowLeft}{ArrowUp}')
    expect(button('Connect to Office PC')).toHaveFocus()
  })

  it('say why files cannot go there', async () => {
    const { user, change } = await show()
    expect(button('Folders of Office PC')).not.toHaveAttribute('aria-disabled')
    const off = 'Connections are turned off on Travel laptop. Turn them on in NodeDesk there.'
    await user.click(button('More for Travel laptop'))
    for (const name of ['Send files', 'Show folders']) expect(screen.getByRole('menuitem', { name })).toHaveAccessibleDescription(off)
    await user.keyboard('{Escape}')
    expect(screen.queryByText(off)).toBeNull()
    await sendTo(user, 'Travel laptop')
    expect(screen.getByText(off)).toBeVisible()
    // With the keyboard, the way back leads to the same button.
    await user.click(button('Dismiss'))
    expect(screen.queryByText(off)).toBeNull()
    expect(button('More for Travel laptop')).toHaveFocus()
    await user.keyboard('{Enter}{Enter}')
    expect(screen.getByText(off)).toBeVisible()
    // Somebody turned them on there.
    await act(() => change({ devices: usual.devices.map(device => ({ ...device, here: 'yes' as const })) }))
    expect(screen.queryByText(off)).toBeNull()
    expect(button('Send files to My phone')).not.toHaveAttribute('aria-disabled')
    expect(screen.queryByRole('button', { name: 'Connect to My phone' })).toBeNull()
  })

  it('say why also to somebody who has scrolled down, at every press', async () => {
    const shown = vi.fn(function (this: Element) { return this.textContent })
    HTMLElement.prototype.scrollIntoView = shown
    try {
      const { user } = await show()
      expect(shown).not.toHaveBeenCalled()
      await sendTo(user, 'Living room')
      await sendTo(user, 'Living room')
      expect(shown.mock.results.map(({ value }) => value)).toEqual(Array(2).fill('Living room is not there at the moment.'))
    } finally {
      delete (HTMLElement.prototype as Partial<HTMLElement>).scrollIntoView
    }
  })

  it('say how long ago something was, also when the window stays open', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    await show({ devices: [{ ...usual.devices[0], here: 'no', seen: Math.floor(Date.now() / 1000) - 90 }] })
    expect(rows()).toEqual(['Office PCOffline · last online a minute ago'])
    await act(() => vi.advanceTimersByTimeAsync(61_000))
    expect(rows()).toEqual(['Office PCOffline · last online 2 minutes ago'])
  })

  it('can be found by their names when there are many', async () => {
    const { user, change } = await show()
    expect(screen.queryByRole('searchbox')).toBeNull()
    await user.click(button('Find a device'))
    const many = [...usual.devices, ...['Attic', 'Garage', 'Kitchen', 'Studio'].map(name => ({ ...usual.devices[0], id: name, name }))]
    await act(() => change({ devices: many }))
    const find = screen.getByRole('searchbox', { name: 'Find a device' })
    await user.type(find, ' LIVING')
    expect(rows()).toHaveLength(1)
    await user.type(find, ' x')
    expect(list().queryAllByRole('listitem')).toEqual([])
    expect(screen.getByText('No device has “LIVING x” in its name.')).toBeVisible()
    await act(() => change({ devices: usual.devices }))
    // Closed, what was typed there does not count any more.
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('searchbox')).toBeNull()
    expect(button('Find a device')).toHaveFocus()
    expect(rows()).toHaveLength(4)
  })

  it('have a card if they are PCs that are there, and one row opens for all others', async () => {
    const { user } = await show({}, true)
    expect(screen.getByText('1 online')).toBeVisible()
    expect(rows()).toEqual(['Office PCOnline'])
    const others = () => button('Other devices3')
    expect(others()).toHaveAttribute('aria-expanded', 'false')
    await user.click(others())
    expect(rows()).toHaveLength(4)
    await user.click(others())
    expect(rows()).toHaveLength(1)
    await user.click(others())
    // It stays as somebody left it.
    await user.click(button('Settings'))
    await user.click(button('Back'))
    expect(others()).toHaveAttribute('aria-expanded', 'true')
  })

  it('are all to be seen when none is there', async () => {
    await show({ devices: usual.devices.slice(2) }, true)
    expect(screen.getByText('None online')).toBeVisible()
    expect(button('Other computers2')).toHaveAttribute('aria-expanded', 'true')
  })

  it('are found behind the closed row too, and it closes again afterwards', async () => {
    const { user } = await show({}, true)
    await user.keyboard('/')
    await user.type(screen.getByRole('searchbox'), 'living')
    expect(rows()).toEqual(['Living roomOffline · last online yesterday'])
    await user.keyboard('{Escape}')
    expect(rows()).toEqual(['Office PCOnline'])
  })

  it('are connected to only once, and a card has one button for each thing', async () => {
    const { user, asked } = await show()
    const card = within(list().getAllByRole('listitem')[0])
    expect(card.getAllByRole('button').map(one => one.getAttribute('aria-label'))).toEqual(['Folders of Office PC', 'Connect to Office PC', 'More for Office PC'])
    await user.click(button('Folders of Office PC'))
    expect(asked('computer_connect')).toEqual([])
    await user.click(button('Back'))
    await user.click(button('Connect to Office PC'))
    await waitFor(() => expect(asked('computer_connect')).toHaveLength(1))
  })

  it('come with the plus, which says how and goes away when one is there', async () => {
    const { user, change } = await show()
    await user.click(button('Add a computer'))
    const steps = within(screen.getByRole('dialog', { name: 'Add a computer' }))
    expect(steps.getByText('Install NodeDesk on your phone or on another PC')).toBeVisible()
    expect(steps.getByText('ann@example.com')).toBeVisible()
    await act(() => change({ devices: [...usual.devices, tablet] }))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(rows()).toContain('Kitchen tabletAdded just now')
  })

  it('say whose they are', async () => {
    const { user } = await show()
    await user.click(button('Your account'))
    const account = within(screen.getByRole('dialog', { name: 'Your account' }))
    expect(account.getByText('ann@example.com')).toBeVisible()
    await user.click(account.getByRole('button', { name: 'Settings' }))
    expect(title()).toHaveTextContent('Settings')
  })
})

describe('Quitting', () => {
  it('asks first while files are on their way, wherever somebody is', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    await act(() => emit('files-quit'))
    expect(within(screen.getByRole('dialog', { name: 'Quit NodeDesk?' })).getByText('Files are still on their way. They go on when NodeDesk is open again.')).toBeVisible()
    await user.click(button('Keep running'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('files_quit')).toEqual([])
    await act(() => emit('files-quit'))
    await user.click(button('Quit'))
    expect(asked('files_quit')).toHaveLength(1)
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
