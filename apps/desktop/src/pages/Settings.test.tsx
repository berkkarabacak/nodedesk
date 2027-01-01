import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import App from '../App'
import { pretend, usual } from '../dev/pretend'
import type { Remote } from '../lib/remote'
import { LID, MENU, SAVE_IN, SHARE, TELL } from '../lib/words'
import { button, show, title } from '../test/show'
import { LID_DONE } from './home/Notice'

const row = (name: string) => screen.getByRole('switch', { name })
/** Opens the settings of a PC in this state. */
async function settings(state?: Partial<Remote>) {
  const pc = await show(state)
  await pc.user.click(button('Settings'))
  return pc
}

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

  it('are the same on all devices until somebody turns that off', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    const same = within(screen.getByRole('region', { name: 'Account' })).getByRole('switch', { name: 'Same settings on all devices' })
    expect(same).toBeChecked()
    expect(same).toHaveAccessibleDescription(/^Your settings and shortcuts are kept in your Google account\./)
    await user.click(same)
    expect(asked('choices_together')).toEqual([{ on: false }])
    await waitFor(() => expect(same).not.toBeChecked())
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
    await user.click(await screen.findByRole('button', { name: /^About NodeDesk ?Version 2\.0\.0$/ }))
    expect(screen.getByText('Version 2.0.0')).toBeVisible()
    expect(screen.getByRole('link', { name: 'source code' })).toHaveAttribute('href', 'https://github.com/berkkarabacak/nodedesk')
    expect(screen.getByRole('link', { name: 'privacy' })).toHaveAttribute('href', 'https://berkkarabacak.github.io/nodedesk/privacy.html')
    for (const page of ['Licences', 'AI helper', 'Voice control', 'Windows Remote Desktop', 'Past connections']) {
      await user.click(button(new RegExp('^' + page)))
      expect(screen.getByRole('heading', { level: 1, name: page })).toHaveFocus()
      await user.click(button('Back'))
    }
    await user.click(button('Back'))
    expect(title()).toHaveFocus()
  })
})

describe('The groups of the settings', () => {
  it('say in one line how things are while they are closed', async () => {
    const { user, choose } = await settings()
    expect(await screen.findByRole('button', { name: /^Using another PC ?Automatic picture, sound on, touch$/ })).toHaveAttribute('aria-expanded', 'false')
    act(() => void choose({ quality: 'saver', sound: false, touchpad: true, folder: 'Pictures' }))
    expect(await screen.findByRole('button', { name: /^Using another PC ?Less data, sound off, touchpad$/ })).toBeVisible()
    await user.click(button('This PC'))
    expect(button(/^This PC ?Your devices can connect$/)).toBeVisible()
    await user.click(button('Files'))
    expect(button(/^Files ?Files you receive are in Pictures\.$/)).toBeVisible()
    // Only the one of the account, which is always open.
    expect(screen.getAllByRole('switch')).toEqual([row('Same settings on all devices')])
  })

  it('change how another PC is seen, heard and used', async () => {
    const { user, asked } = await settings()
    await user.click(await screen.findByRole('button', { name: /^Using another PC/ }))
    expect(screen.getByRole('radio', { name: 'Automatic' })).toBeChecked()
    await user.click(screen.getByRole('radio', { name: 'Sharpest' }))
    await waitFor(() => expect(screen.getByRole('radio', { name: 'Sharpest' })).toBeChecked())
    await user.click(row('Play the sound of the other PC'))
    await user.click(row('Windows key and Alt+Tab go to the other PC'))
    await user.click(screen.getByRole('radio', { name: 'Touchpad' }))
    await waitFor(() => expect(screen.getByRole('radio', { name: 'Touchpad' })).toBeChecked())
    expect(row('Play the sound of the other PC')).not.toBeChecked()
    expect(row('Windows key and Alt+Tab go to the other PC')).not.toBeChecked()
    expect(asked('choices_change')).toEqual([{ patch: { quality: 'sharp' } }, { patch: { sound: false } }, { patch: { keys: false } }, { patch: { touchpad: true } }])
  })

  it('turn the microphone on PCs that are opened off and on again', async () => {
    const { user } = await settings()
    await user.click(await screen.findByRole('button', { name: /^Using another PC/ }))
    const automatic = () => row('Use my microphone on PCs I open')
    expect(automatic()).toBeChecked()
    expect(automatic()).toHaveAccessibleDescription('Programs there hear you, as if you sat in front of them. You can turn it off for one PC in its sound panel.')
    await user.click(automatic())
    expect(automatic()).not.toBeChecked()
    expect(localStorage.getItem('microphoneDefault')).toBe('off')
    await user.click(automatic())
    expect(automatic()).toBeChecked()
    expect(localStorage.getItem('microphoneDefault')).toBeNull()
  })

  it('turn the shared clipboard off and on again', async () => {
    const { user, asked } = await settings()
    const shared = () => within(screen.getByRole('region', { name: 'This PC' })).getByRole('switch', { name: SHARE[0] })
    await waitFor(() => expect(shared()).toBeChecked())
    await user.click(shared())
    await waitFor(() => expect(shared()).not.toBeChecked())
    await user.click(shared())
    await waitFor(() => expect(shared()).toBeChecked())
    expect(asked('choices_change')).toEqual([{ patch: { clipboard: false } }, { patch: { clipboard: true } }])
  })

  it('are not there for what this PC cannot keep', async () => {
    const { user, answers, calls } = await show()
    answers.choices_status = () => { throw 'unknown command' }
    calls.length = 0
    await user.click(button('Settings'))
    await waitFor(() => expect(calls.some(([name]) => name === 'choices_status')).toBe(true))
    expect(await screen.findByRole('button', { name: /^About NodeDesk/ })).toBeVisible()
    expect(row('Allow connections to this PC')).toBeChecked()
    expect(screen.queryByRole('switch', { name: SHARE[0] })).toBeNull()
    expect(screen.queryByRole('button', { name: /^(Files|Using another PC)/ })).toBeNull()
  })
})

describe('Files from other devices', () => {
  const change = () => screen.findByRole('button', { name: 'Change the folder for received files' })
  const files = () => within(screen.getByRole('region', { name: 'Files' }))

  it('go to the folder that somebody chose', async () => {
    const { user, asked } = await settings()
    await user.click(await change())
    expect(files().getByText(SAVE_IN)).toBeVisible()
    expect(await files().findByText('Pictures')).toBeVisible()
    expect(asked('choices_folder')).toHaveLength(1)
    await user.click(row(TELL[0]))
    await waitFor(() => expect(row(TELL[0])).not.toBeChecked())
    await user.click(row(MENU[0]))
    await waitFor(() => expect(row(MENU[0])).not.toBeChecked())
    expect(asked('choices_change')).toEqual([{ patch: { tell: false } }, { patch: { menu: false } }])
  })

  it('stay where they were if the other folder does not take any', async () => {
    const { user, answers } = await settings()
    const why = 'NodeDesk may not save files in Windows. Choose another folder.'
    answers.choices_folder = () => { throw why }
    await user.click(await change())
    expect(await files().findByText(why)).toBeVisible()
    // The next try begins without the old sentence.
    answers.choices_folder = () => {}
    await user.click(await change())
    expect(await files().findByText('Downloads')).toBeVisible()
    expect(files().queryByText(why)).toBeNull()
  })
})

describe('This PC in the settings', () => {
  const stayOn = () => screen.queryByRole('button', { name: 'Keep it on while plugged in' })

  it('says something about the lid only if closing it matters', async () => {
    await settings()
    expect(row('Stay awake while plugged in')).toBeVisible()
    expect(screen.queryByText(LID[0])).toBeNull()
  })

  it('can stay on with the lid closed, also after the line on the start page was closed', async () => {
    const { user, asked, choose } = await show({ lidSleeps: true })
    act(() => void choose({ lidRead: true }))
    await user.click(button('Settings'))
    expect(screen.getByText(LID[1])).toBeVisible()
    await user.click(stayOn()!)
    expect(await screen.findByText(LID_DONE)).toBeVisible()
    expect(asked('remote_lid')).toHaveLength(1)
    expect(stayOn()).toBeNull()
    expect(button('This PC')).toHaveFocus()
  })

  it('says it if the lid could not be changed', async () => {
    const { user, answers } = await settings({ lidSleeps: true })
    answers.remote_lid = () => { throw 'Windows did not allow this change.' }
    await user.click(stayOn()!)
    expect(await screen.findByText('Windows did not allow this change.')).toBeVisible()
    expect(stayOn()).toBeEnabled()
    expect(screen.queryByText(LID_DONE)).toBeNull()
  })

  it('says in the row of a switch why it did not work', async () => {
    const { user, answers } = await settings()
    answers.remote_settings = () => { throw 'Starting with Windows could not be changed.' }
    await user.click(row('Start with Windows'))
    await waitFor(() => expect(row('Start with Windows')).toHaveAccessibleDescription('Starting with Windows could not be changed.'))
    expect(row('Start with Windows')).toBeChecked()
    expect(row('Stay awake while plugged in')).toHaveAccessibleDescription(/^Your devices cannot use a PC/)
  })

  it('explains why it should stay awake to whoever turned that off', async () => {
    const { user } = await settings()
    const awake = () => row('Stay awake while plugged in')
    expect(awake()).toHaveAccessibleDescription('Your devices cannot use a PC that is asleep or locked.')
    await user.click(awake())
    await waitFor(() => expect(awake()).toHaveAccessibleDescription(/Many laptops lock themselves .* so the PC stays unlocked\.$/))
  })
})

describe('A report', () => {
  it('is saved where received files go, and says why if it is not', async () => {
    const { user, answers, asked } = await settings()
    await user.click(await screen.findByRole('button', { name: /^About NodeDesk/ }))
    answers.report_save = () => 'NodeDesk report 1.txt'
    await user.click(button('Save'))
    expect(await screen.findByText('NodeDesk report 1.txt is in your Downloads folder.')).toBeVisible()
    expect(asked('report_save')).toEqual([{ at: expect.stringMatching(/^\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d$/) }])
    answers.report_save = () => Promise.reject('The report could not be saved.')
    await user.click(button('Save'))
    expect(await screen.findByText('The report could not be saved.')).toBeVisible()
  })
})

describe('The version', () => {
  const about = async () => within(await screen.findByRole('region', { name: 'About NodeDesk' }))
  const open = async (user: ReturnType<typeof userEvent.setup>) => user.click(await screen.findByRole('button', { name: /^About NodeDesk/ }))

  it('is not called the newest one before somebody asked', async () => {
    const { user } = await settings()
    await open(user)
    expect((await about()).getByText('NodeDesk updates itself.')).toBeVisible()
    expect((await about()).queryByText(/no newer|newest|up to date/)).toBeNull()
  })

  it('can be looked for, and is called the newest one if there is nothing newer', async () => {
    const { user, answers, asked, offer } = await settings()
    await open(user)
    let answer = (_: unknown) => {}
    answers.update_look = () => new Promise(done => { answer = done })
    await user.click(button('Check for updates'))
    expect((await about()).getByText(/^NodeDesk looks for a newer version\./)).toBeVisible()
    await user.click(button('Check for updates'))
    expect(asked('update_look')).toHaveLength(1)
    await act(async () => answer({ state: 'none', version: '' }))
    expect((await about()).getByText('This is the newest version.')).toBeVisible()
    // Later there is one after all, and it is taken back again.
    await act(async () => void offer({ state: 'ready', version: '2.1.0' }))
    await act(async () => void offer({ state: 'none', version: '2.0.0' }))
    expect((await about()).queryByText('This is the newest version.')).toBeNull()
  })

  it('that was found can be installed there', async () => {
    const { user, answers, asked, offer } = await settings()
    await open(user)
    answers.update_look = () => { const now = { state: 'ready', version: '2.1.0' } as const; void offer(now); return now }
    await user.click(button('Check for updates'))
    await user.click(await screen.findByRole('button', { name: 'Update now' }))
    expect(asked('update_install')).toHaveLength(1)
    expect(screen.queryByRole('button', { name: 'Check for updates' })).toBeNull()
  })

  it('says why it could not be looked for, and can be tried again', async () => {
    const { user, answers } = await settings()
    await open(user)
    const why = 'NodeDesk could not get the newest version. Check the internet connection and try again.'
    answers.update_look = () => Promise.reject(why)
    await user.click(button('Check for updates'))
    expect(await (await about()).findByText(why)).toBeVisible()
    answers.update_look = () => ({ state: 'none', version: '' })
    await user.click(button('Check for updates'))
    expect(await (await about()).findByText('This is the newest version.')).toBeVisible()
  })

  it('can be updated at once', async () => {
    const { user, offer, asked } = await settings()
    act(() => void offer({ state: 'ready', version: '2.1.0' }))
    expect(await screen.findByRole('button', { name: /^About NodeDesk ?NodeDesk 2\.1\.0 is ready\./ })).toBeVisible()
    await open(user)
    await user.click(button('Update now'))
    expect(await screen.findByText(/^NodeDesk 2\.1\.0 is being installed\./)).toBeVisible()
    expect(asked('update_install')).toHaveLength(1)
    expect(button('About NodeDesk')).toHaveFocus()
  })

  it('leads to the website if it could not be updated', async () => {
    const { user, offer } = await settings()
    act(() => void offer({ state: 'failed', version: '2.1.0' }))
    await open(user)
    expect(await screen.findByText('NodeDesk 2.1.0 could not be installed by itself.')).toBeVisible()
    expect(screen.getByRole('link', { name: 'Get it from the website' })).toHaveAttribute('href', 'https://berkkarabacak.github.io/nodedesk/')
  })
})

describe('The microphone for other devices', () => {
  it('is set up with one button, and its maker is named', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    expect(await screen.findByText(/Windows asks for your approval\.$/)).toBeVisible()
    expect(screen.getByRole('link', { name: 'www.vb-cable.com' })).toHaveAttribute('href', 'https://www.vb-cable.com') // names-ok: its licence asks for it
    await user.click(button('Set up'))
    expect(await screen.findByText(/can hear your phone and your other PCs with it/)).toBeVisible()
    expect(asked('cable_set_up')).toHaveLength(1)
    expect(screen.queryByRole('button', { name: 'Set up' })).toBeNull()
  })

  it('says so when nobody has approved it', async () => {
    pretend(usual, undefined, null, true)
    render(<App />)
    const user = userEvent.setup()
    await screen.findByRole('heading', { level: 1 })
    await user.click(button('Settings'))
    await user.click(await screen.findByRole('button', { name: 'Set up' }))
    expect(await screen.findByText('Windows did not get your approval, so nothing has changed.')).toBeVisible()
    expect(button('Set up')).toBeEnabled()
  })
})

describe('Control from a browser', () => {
  const browsers = () => screen.queryByRole('switch', { name: 'Allow control from a browser' })

  it('is off until somebody allows it, and not offered while nobody may come in', async () => {
    const { user } = await show()
    await user.click(button('Settings'))
    expect(browsers()).not.toBeChecked()
    await user.click(browsers()!)
    await waitFor(() => expect(browsers()).toBeChecked())
    await user.click(screen.getByRole('switch', { name: 'Allow connections to this PC' }))
    await waitFor(() => expect(browsers()).toBeNull())
  })
})

describe('The lock screen', () => {
  const guarded = () => screen.getByRole('switch', { name: 'Reach this PC when it is locked' })

  it('can be reached after one approval, and the PC only has to stay awake then', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    expect(screen.getByText(/cannot use a PC that is asleep or locked/)).toBeVisible()
    await user.click(guarded())
    await waitFor(() => expect(guarded()).toBeChecked())
    expect(screen.queryByText(/asleep or locked/)).toBeNull()
    await user.click(guarded())
    await waitFor(() => expect(guarded()).not.toBeChecked())
    expect(asked('guard_change')).toEqual([{ on: true }, { on: false }])
  })
})

describe('Programs that run as administrator', () => {
  const reaching = () => screen.getByRole('switch', { name: 'Control programs that run as administrator' })

  it('are turned on and off without another question, and say what that costs', async () => {
    const { user, asked } = await show()
    await user.click(button('Settings'))
    expect(screen.getByText(/could misuse it to get the same rights/)).toBeVisible()
    await user.click(reaching())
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
    expect(await screen.findByText('Windows did not get your approval, so nothing has changed.')).toBeVisible()
    expect(reaching()).not.toBeChecked()
  })
})
