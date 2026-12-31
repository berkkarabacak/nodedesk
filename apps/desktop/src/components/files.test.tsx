import { emit } from '@tauri-apps/api/event'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { job, past, usual } from '../dev/pretend'
import type { Device, Remote } from '../lib/remote'
import { button, rows, show, title } from '../test/show'
import { SendTo } from './SendTo'

const [office, phone, living, laptop] = usual.devices
const studio: Device = { ...office, id: 'studio', name: 'Studio' }
const two: Partial<Remote> = { devices: [office, studio, living, phone] }

const strip = () => within(screen.getByRole('region', { name: 'Files on their way' }))
const strips = () => strip().getAllByRole('listitem').map(line => line.textContent)
const noStrip = () => expect(screen.queryByRole('region', { name: 'Files on their way' })).toBeNull()
const received = () => within(screen.getByRole('region', { name: 'Sent and received' }))
const lines = () => received().queryAllByRole('listitem').map(line => line.textContent)
const dialog = (name: string) => within(screen.getByRole('dialog', { name }))
const news = () => document.getElementById('news')

/** Holds files over the card of this device, or beside all of them. */
async function hold(name: string | null, how: 'enter' | 'over' | 'drop' | 'leave' = 'enter') {
  document.elementFromPoint = () => (name ? screen.getByText(name, { selector: 'li[data-device] p' }) : document.body)
  await act(() => emit('tauri://drag-' + how, { paths: ['C:\\Lake.jpg', 'C:\\Boat.jpg'], position: { x: 5, y: 5 } }))
}
afterEach(() => { Reflect.deleteProperty(document, 'elementFromPoint') })

describe('Sending files with buttons', () => {
  it('asks whether files or a folder, and Windows does the rest', async () => {
    const { user, asked } = await show()
    await user.click(button('Send files to Office PC'))
    expect(dialog('Send to Office PC').getByText('Choose files or a whole folder. You can also drop them on the name of a device.')).toBeVisible()
    expect(screen.queryByText(/Open NodeDesk on the phone/)).toBeNull()
    expect(button('Choose files')).toHaveFocus()
    await user.click(button('Choose files'))
    expect(screen.queryByRole('dialog')).toBeNull()
    await user.click(button('Send files to Office PC'))
    await user.click(button('Choose a folder'))
    expect(asked('files_pick')).toEqual([{ to: 'office', folder: false }, { to: 'office', folder: true }])
    await user.click(button('Send files to Office PC'))
    await user.click(button('Cancel'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(asked('files_pick')).toHaveLength(2)
  })

  it('says that somebody has to open NodeDesk on a phone', async () => {
    const { user, asked, deliver } = await show()
    await user.click(button('Send files to My phone'))
    expect(dialog('Send to My phone').getByText('Open NodeDesk on the phone. The files go as soon as it is open.')).toBeVisible()
    await user.click(button('Choose files'))
    expect(asked('files_pick')).toEqual([{ to: 'phone', folder: false }])
    await act(() => deliver({ jobs: [job({ with: { id: 'phone', name: 'My phone', phone: true }, state: 'waiting', why: 'away', left: null })] }))
    expect(strips()).toEqual(['12 files to My phoneOpen NodeDesk on My phone, and then it goes on.Cancel'])
  })

  it('says below the title what went wrong, until somebody has read it', async () => {
    const { user, answers } = await show({ devices: [office, living] })
    answers.files_pick = () => { throw 'These are too many files at once.' }
    await user.click(button('Send files to Office PC'))
    await user.click(button('Choose files'))
    await waitFor(() => expect(news()).toHaveTextContent('These are too many files at once.'))
    await user.click(within(news()!).getByRole('button', { name: 'Dismiss' }))
    expect(news()).toBeEmptyDOMElement()
  })

  it('closes the question when that PC is removed meanwhile', async () => {
    const { user, change } = await show()
    await user.click(button('Send files to Office PC'))
    await act(() => change({ devices: [phone, living] }))
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('says in the window of the other PC how to get a file from there', async () => {
    const onChoose = vi.fn(), onClose = vi.fn()
    render(<SendTo pc="Office PC" inside onChoose={onChoose} onClose={onClose} />)
    expect(screen.getByText('To get a file from Office PC, copy it there. NodeDesk then offers to save it here.')).toBeVisible()
    await userEvent.click(button('Choose a folder'))
    expect(onChoose).toHaveBeenCalledExactlyOnceWith(true)
  })
})

describe('Ctrl+O', () => {
  it('sends to the only device that can take them', async () => {
    const { user } = await show({ devices: [office, living, laptop] })
    await user.keyboard('{Control>}o{/Control}')
    expect(dialog('Send to Office PC').getByRole('button', { name: 'Choose files' })).toHaveFocus()
    // A question is open already.
    await user.keyboard('{Control>}o{/Control}')
    expect(screen.getAllByRole('dialog')).toHaveLength(1)
  })

  it('asks which one when there are several, and says why one cannot take files', async () => {
    const { user, asked } = await show(two)
    await user.keyboard('{Control>}o{/Control}')
    const which = dialog('Send to which device?')
    expect(which.getAllByRole('listitem').map(line => line.textContent)).toEqual(['Office PCOnline', 'StudioOnline', 'Living roomOffline · last online yesterday', 'My phoneUsed today'])
    expect(button(/^Office PC/)).toHaveFocus()
    await user.click(button(/^Living room/))
    expect(which.getByRole('status')).toHaveTextContent('Living room is not there at the moment.')
    await user.click(button(/^Studio/))
    await user.click(dialog('Send to Studio').getByRole('button', { name: 'Choose files' }))
    expect(asked('files_pick')).toEqual([{ to: 'studio', folder: false }])
  })

  it('means the PC that has the focus', async () => {
    const { user } = await show(two)
    button('Connect to Studio').focus()
    await user.keyboard('{Control>}o{/Control}')
    expect(screen.getByRole('dialog', { name: 'Send to Studio' })).toBeVisible()
    await user.click(button('Cancel'))
    button('Connect to Living room').focus()
    await user.keyboard('{Control>}o{/Control}')
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(news()).toHaveTextContent('Living room is not there at the moment.')
  })

  it('says when no PC is there, and does nothing on other pages', async () => {
    const { user } = await show({ devices: [living, laptop] })
    await user.keyboard('{Control>}o{/Control}')
    expect(news()).toHaveTextContent('None of your PCs is there at the moment.')
    await user.click(button('Settings'))
    await user.keyboard('{Control>}o{/Control}')
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(title()).toHaveTextContent('Settings')
  })
})

describe('Dropping files', () => {
  it('shows on every card and below them what happens when somebody lets go', async () => {
    const { asked } = await show()
    await hold('Office PC')
    expect(rows()).toEqual([
      'Office PCOnlineLet go to send', 'My phoneUsed todaySend to My phone',
      'Living roomOffline · last online yesterdayLiving room is not there at the moment.',
      'Travel laptopConnections are turned off thereConnections are turned off on Travel laptop. Turn them on in NodeDesk there.',
    ])
    expect(strips()).toEqual(['Let go to send the files to Office PC.They land in the Downloads folder there.'])
    await hold('My phone', 'over')
    expect(rows()[0]).toBe('Office PCOnlineSend to Office PC')
    expect(strips()).toEqual(['Let go to send the files to My phone.They land in the Downloads folder there.'])
    await hold(null, 'leave')
    expect(rows()[0]).toBe('Office PCOnlineConnectSend files')
    noStrip()
    expect(asked('files_send')).toEqual([])
  })

  it('sends to the PC below the pointer', async () => {
    const { asked } = await show(two)
    await hold('Studio')
    await hold('Studio', 'drop')
    expect(asked('files_send')).toEqual([{ to: 'studio', paths: ['C:\\Lake.jpg', 'C:\\Boat.jpg'] }])
  })

  it('sends beside the devices to the only one that can take them', async () => {
    const { asked } = await show({ devices: [office, living, laptop] })
    await hold(null)
    expect(strips()[0]).toContain('Let go to send the files to Office PC.')
    await hold(null, 'drop')
    expect(asked('files_send')).toHaveLength(1)
  })

  it('asks beside several PCs which one, and one click sends', async () => {
    const { user, asked } = await show(two)
    await hold(null)
    expect(strips()[0]).toContain('Let go and choose a device.')
    await hold(null, 'drop')
    expect(asked('files_send')).toEqual([])
    await user.click(dialog('Send to which device?').getByRole('button', { name: /^Studio/ }))
    expect(asked('files_send')).toEqual([{ to: 'studio', paths: ['C:\\Lake.jpg', 'C:\\Boat.jpg'] }])
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('says why nothing was sent', async () => {
    const { asked } = await show()
    await hold('Living room')
    await hold('Living room', 'drop')
    expect(news()).toHaveTextContent('Living room is not there at the moment.')
    expect(asked('files_send')).toEqual([])
  })

  it('makes room when its own question is open, but not for another one', async () => {
    const { user, asked } = await show()
    await user.click(button('Send files to Office PC'))
    await hold('Office PC')
    expect(screen.queryByRole('dialog')).toBeNull()
    await hold(null, 'leave')
    await user.click(button('More for Office PC'))
    await user.click(screen.getByRole('menuitem', { name: 'Remove' }))
    await hold('Office PC')
    await hold('Office PC', 'drop')
    expect(screen.getByRole('dialog', { name: 'Remove Office PC?' })).toBeVisible()
    expect(asked('files_send')).toEqual([])
  })
})

describe('Files on their way', () => {
  it('says how far they are, on the card too, and can stop them', async () => {
    const { user, asked, deliver } = await show()
    noStrip()
    await act(() => deliver({ jobs: [job()] }))
    expect(strips()).toEqual(['3 of 12 files to Office PC, 2 minutes left700 MB of 2 GBCancel'])
    expect(strip().getByRole('progressbar', { name: '12 files to Office PC' })).toHaveValue(0.35)
    expect(rows()[0]).toContain('Online · sending 3 of 12 files')
    await user.click(button('Cancel 12 files to Office PC'))
    expect(asked('files_cancel')).toEqual([{ id: 'job' }])
    // Whoever cancelled knows it. The list has it.
    noStrip()
    expect(title()).toHaveFocus()
    expect(lines()).toEqual(['12 files to Office PCCancelled, just now'])
  })

  it('can wait until somebody wants it to go on', async () => {
    const { user, asked, deliver } = await show()
    await act(() => deliver({ jobs: [job(), job({ id: 'in', out: false, with: phone })] }))
    // What comes in can only be paused where it comes from.
    expect(strip().getAllByRole('button', { name: /^Pause/ })).toHaveLength(1)
    await user.click(button('Pause 12 files to Office PC'))
    expect(strips()[1]).toBe('Paused: 12 files to Office PC700 MB of 2 GBGo onCancel')
    expect(strip().getAllByRole('progressbar')).toHaveLength(2)
    expect(strip().queryByRole('button', { name: /^Pause/ })).toBeNull()
    await user.click(button('Go on: 12 files to Office PC'))
    expect(asked('files_pause')).toEqual([{ id: 'job', on: true }, { id: 'job', on: false }])
    expect(strip().queryByRole('button', { name: /^Go on/ })).toBeNull()
  })

  it('asks before very much takes a detour', async () => {
    const { user, asked, deliver } = await show()
    await act(() => deliver({ jobs: [job({ state: 'waiting', why: 'far', nth: 0, bytes: 0, left: null, direct: null, size: 400e9 })] }))
    expect(strips()[0]).toContain('Waiting for a direct way to Office PC.')
    await user.click(button('Send anyway: 12 files to Office PC'))
    expect(asked('files_anyway')).toEqual([{ id: 'job' }])
    expect(strip().queryByRole('button', { name: /^Send anyway/ })).toBeNull()
  })

  it('says that everything is read again, and in the list that it was', async () => {
    const { deliver } = await show()
    await act(() => deliver({ jobs: [job({ state: 'reading', left: 130 })] }))
    expect(strips()).toEqual(['12 files to Office PC, 2 minutes leftEverything is there. Office PC reads it again to be sure.Cancel'])
    expect(strip().getByRole('progressbar', { name: '12 files to Office PC' })).toHaveValue(0.35)
    await act(() => deliver({ jobs: [], past: [past({ id: 'job', same: 12 })] }))
    expect(strips()[0]).toContain('Read again, everything is the same.')
    expect(lines()).toEqual(['12 files to Office PCIn Downloads on Office PC, just now · 2 GB · checked'])
  })

  it('says for everything that waits what it waits for', async () => {
    const { deliver } = await show()
    const still = { state: 'waiting', nth: 0, bytes: 0, left: null, direct: null } as const
    await act(() => deliver({ jobs: [job(), job({ ...still, id: 'next', files: 2, size: 9e6 }), job({ ...still, id: 'away', with: living, why: 'away', bytes: 1e9 })] }))
    expect(strips()).toEqual([
      '3 of 12 files to Office PC, 2 minutes left700 MB of 2 GBCancel', 'Next: 2 files to Office PC0 bytes of 9 MBCancel',
      '12 files to Living roomWaiting for Living room. It goes on by itself.Cancel',
    ])
    // Where a part arrived already, that part stays visible.
    expect(strip().getAllByRole('progressbar').map(one => (one as HTMLProgressElement).value)).toEqual([0.35, 0.5])
  })

  it('has three lines at most, first what moves, and shows the others when somebody wants', async () => {
    const { user, deliver } = await show()
    const waits = ['a', 'b', 'c'].map(id => job({ id, state: 'waiting', why: null, left: null, files: 2 }))
    await act(() => deliver({ jobs: [...waits, job(), job({ id: 'in', out: false, with: phone })] }))
    expect(strips()).toHaveLength(3)
    expect(strips()[0]).toContain('3 of 12 files to Office PC')
    expect(strips()[1]).toContain('3 of 12 files from My phone')
    expect(strip().getByText('and 2 more')).toBeVisible()
    await user.click(strip().getByRole('button', { name: 'Show all' }))
    expect(strips()).toHaveLength(5)
    expect(strip().getAllByRole('listitem')[3]).toHaveFocus()
    await act(() => deliver({ jobs: [job()] }))
    await act(() => deliver({ jobs: [...waits, job()] }))
    expect(strips()).toHaveLength(3)
  })

  it('names what comes next when that has no line of its own', async () => {
    const { deliver } = await show()
    const other = (id: string) => job({ id, with: { id, name: id } })
    await act(() => deliver({ jobs: [job(), other('b'), other('c'), job({ id: 'next', state: 'waiting', files: 2 })] }))
    expect(strips()[0]).toContain('Next: 2 files to Office PC')
  })

  it('reads out a new state, and not every percent', async () => {
    const { deliver } = await show()
    const reader = () => document.querySelector('[role="status"][aria-atomic="false"]')
    expect(reader()).toBeEmptyDOMElement()
    await act(() => deliver({ jobs: [job({ state: 'looking' })] }))
    expect(reader()).toHaveTextContent('Looking through the files for Office PC…')
    await act(() => deliver({ jobs: [job()] }))
    expect(reader()).toHaveTextContent('12 files to Office PC')
    const line = reader()!.innerHTML
    await act(() => deliver({ jobs: [job({ nth: 4, bytes: 9e8, left: 60 })] }))
    expect(reader()!.innerHTML).toBe(line)
    await act(() => deliver({ jobs: [job({ state: 'waiting', why: 'away' })] }))
    expect(reader()).toHaveTextContent('Waiting for Office PC. It goes on by itself.')
    await act(() => deliver({ jobs: [], past: [past({ id: 'job', state: 'failed', why: 'full' })] }))
    expect(reader()).toHaveTextContent('12 files did not get to Office PC. Office PC does not have enough free space.')
  })
})

describe('How files ended', () => {
  it('goes away by itself if all is well, but not below a pointer', async () => {
    const { deliver } = await show()
    vi.useFakeTimers()
    await act(() => deliver({ jobs: [job()] }))
    await act(() => deliver({ jobs: [], past: [past({ id: 'job' })] }))
    expect(strips()).toEqual(['12 files to Office PCThey are in the Downloads folder there.'])
    const line = strip().getByRole('listitem')
    // React hears of a pointer that comes with this one.
    act(() => void line.dispatchEvent(new MouseEvent('pointerover', { bubbles: true })))
    await act(() => vi.advanceTimersByTimeAsync(60_000))
    expect(strips()).toHaveLength(1)
    act(() => void line.dispatchEvent(new MouseEvent('pointerout', { bubbles: true, relatedTarget: document.body })))
    await act(() => vi.advanceTimersByTimeAsync(9000))
    noStrip()
    expect(lines()).toHaveLength(1)
  })

  it('opens the folder with what arrived, and can be closed', async () => {
    const { user, asked, deliver, answers } = await show()
    await act(() => deliver({ past: [past({ id: 'in', out: false, files: 3, open: true })] }))
    expect(strips()).toEqual(['3 files from Office PCThey are in your Downloads folder.Open folder'])
    await user.click(button('Open folder with 3 files'))
    expect(asked('files_open')).toEqual([{ id: 'in' }])
    answers.files_open = () => { throw 'It is not in Downloads any more.' }
    await user.click(button('Open folder with 3 files'))
    await waitFor(() => expect(news()).toHaveTextContent('It is not in Downloads any more.'))
    await user.click(strip().getByRole('button', { name: 'Dismiss' }))
    noStrip()
  })

  it('stays when something failed, says why, and can be tried again', async () => {
    const { user, asked, deliver } = await show()
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const failed = past({ id: 'lake', state: 'failed', why: 'inUse', name: 'Lake.mp4', files: 1, failed: 1, again: true })
    await act(() => deliver({ past: [failed] }))
    await act(() => vi.advanceTimersByTimeAsync(60_000))
    vi.useRealTimers()
    expect(strips()).toEqual(['Lake.mp4 did not get to Office PCLake.mp4 is open in another program. Close it there and try again.Try again'])
    await user.click(strip().getByRole('button', { name: 'Try again: Lake.mp4 to Office PC' }))
    expect(asked('files_again')).toEqual([{ id: 'lake' }])
    await waitFor(() => expect(strips()[0]).toContain('Cancel'))
    expect(lines()).toEqual([])
  })

  it('tells it again when the same one fails once more', async () => {
    const { deliver, user } = await show()
    const failed = past({ id: 'job', state: 'failed', why: 'full', again: true })
    await act(() => deliver({ past: [failed] }))
    await user.click(strip().getByRole('button', { name: 'Dismiss' }))
    noStrip()
    await act(() => deliver({ jobs: [job()] }))
    await act(() => deliver({ jobs: [], past: [failed] }))
    expect(strips()).toHaveLength(1)
  })

  it('stays too when only some of it arrived, and says when the other side stopped it', async () => {
    const { deliver } = await show()
    vi.useFakeTimers()
    await act(() => deliver({ past: [
      past({ id: 'some', failed: 2, first: { name: 'Letter.docx', why: 'inUse' } }), past({ id: 'there', state: 'cancelled', why: 'cancelled' }),
    ] }))
    // Two crosses beside each other say what they are for.
    expect(strip().getAllByRole('button', { name: 'Dismiss' }).map(cross => cross.getAttribute('aria-description'))).toEqual(Array(2).fill('12 files to Office PC'))
    expect(strips()).toEqual([
      '12 files to Office PC2 of 12 files were not sent. Letter.docx is open in another program. Close it there and try again.',
      '12 files to Office PCCancelled on Office PC, just now',
    ])
    await act(() => vi.advanceTimersByTimeAsync(9000))
    expect(strips()).toHaveLength(1)
  })

  it('does not tell what ended before the page was open', async () => {
    const { deliver, user } = await show()
    await user.click(button('Settings'))
    await act(() => deliver({ past: [past()] }))
    await user.click(button('Back'))
    await waitFor(() => expect(lines()).toHaveLength(1))
    noStrip()
  })
})

describe('Sent and received', () => {
  // Made when they are needed: on a slow machine these tests take more than a minute.
  const plan = () => past({ id: 'plan', out: false, with: laptop, name: 'Garden plan.pdf', files: 1, size: 2.1e6, open: true })
  const film = () => past({ id: 'film', with: living, state: 'failed', why: 'full', name: 'Film.mp4', files: 1, again: true })

  it('has a line for everything, with what can be done', async () => {
    const { user, asked, deliver } = await show()
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull()
    await act(() => deliver({ past: [plan(), past(), film()] }))
    expect(lines()).toEqual([
      'Garden plan.pdf from Travel laptopIn Downloads, just now · 2.1 MB', '12 files to Office PCIn Downloads on Office PC, just now · 2 GB',
      'Film.mp4 to Living roomLiving room does not have enough free space.Try again',
    ])
    await user.click(button('Open the folder with Garden plan.pdf'))
    expect(asked('files_open')).toEqual([{ id: 'plan' }])
    await user.click(received().getByRole('button', { name: 'Try again: Film.mp4 to Living room' }))
    expect(asked('files_again')).toEqual([{ id: 'film' }])
    await waitFor(() => expect(lines()).toHaveLength(2))
    await user.click(button('Clear'))
    expect(asked('files_clear')).toHaveLength(1)
    expect(await screen.findByText('Files you receive are in Downloads.')).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull()
    expect(title()).toHaveFocus()
  })

  it('says there what could not be opened', async () => {
    const { user, deliver, answers } = await show()
    await act(() => deliver({ past: [plan()] }))
    answers.files_open = () => { throw 'It is not in Downloads any more.' }
    await user.click(button('Open the folder with Garden plan.pdf'))
    expect(await received().findByText('It is not in Downloads any more.')).toBeVisible()
  })

  it('has five lines until somebody wants all', async () => {
    const { user, deliver } = await show()
    await act(() => deliver({ past: Array.from({ length: 7 }, (_, n) => past({ id: `${n}`, name: `${n}.txt` })) }))
    expect(lines()).toHaveLength(5)
    await user.click(received().getByRole('button', { name: 'Show all' }))
    expect(lines()).toHaveLength(7)
    expect(received().queryByRole('button', { name: 'Show all' })).toBeNull()
    expect(received().getAllByRole('listitem')[5]).toHaveFocus()
  })

  it('names another folder that somebody chose', async () => {
    const { deliver, choose } = await show()
    await act(() => choose({ folder: 'Pictures' }))
    expect(received().getByText('Files you receive are in Pictures.')).toBeVisible()
    expect(button('Open Pictures')).toBeVisible()
    await act(() => deliver({ past: [plan()] }))
    expect(lines()[0]).toContain('In Pictures, just now')
    expect(strips()[0]).toContain('It is in your Pictures folder.')
  })
})
