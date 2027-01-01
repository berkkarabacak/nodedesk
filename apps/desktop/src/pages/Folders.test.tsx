import { act, screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { job, past, shown } from '../dev/pretend'
import type { Remote } from '../lib/remote'
import { button, show, title } from '../test/show'

const side = (name: RegExp) => within(screen.getByRole('region', { name }))
const mine = () => side(/^Desk PC/)
const theirs = () => side(/^Office PC/)
const names = (of: ReturnType<typeof side>) => of.getAllByRole('listitem').map(row => row.textContent)

async function open(state: Partial<Remote> = {}) {
  const pc = await show(state)
  await pc.user.click(button('Folders of Office PC'))
  await waitFor(() => expect(screen.getAllByRole('list')).toHaveLength(2))
  return pc
}

describe('The folders of two PCs', () => {
  it('begin at the usual folders and the disks of both', async () => {
    const { asked } = await open()
    expect(title()).toHaveTextContent('Folders of Office PC')
    const places = ['Desktop', 'Documents', 'Downloads', 'Pictures', 'Music', 'Videos', 'Disk C:', 'Disk D:']
    expect(names(mine())).toEqual(places)
    expect(names(theirs())).toEqual(places)
    expect(asked('folders_list')).toEqual([{ device: null, path: [] }, { device: 'office', path: [] }])
    expect(screen.queryByRole('checkbox')).toBeNull()
  })

  it('open on one side without the other, and go back up', async () => {
    const { user } = await open()
    await user.click(theirs().getByRole('button', { name: 'Documents on Office PC' }))
    await user.click(await theirs().findByRole('button', { name: 'Open Letters on Office PC' }))
    await waitFor(() => expect(names(theirs())).toEqual(['Ada.docx21 KB', 'Bank.docx19 KB']))
    expect(names(mine())).toContain('Documents')
    await user.click(button('Up on Office PC'))
    expect(await theirs().findByRole('button', { name: 'Open Letters on Office PC' })).toBeVisible()
    await user.keyboard('{Backspace}')
    expect(await theirs().findByRole('button', { name: 'Documents on Office PC' })).toBeVisible()
    expect(theirs().queryByRole('button', { name: 'Up on Office PC' })).toBeNull()
  })

  it('send and get what is chosen, and nothing else', async () => {
    const { user, asked, calls } = await open()
    expect(mine().getByRole('button', { name: 'Copy to Office PC' })).toBeDisabled()
    await user.click(mine().getByRole('button', { name: 'Documents on this PC' }))
    await user.click(await mine().findByRole('checkbox', { name: 'Letters on this PC' }))
    await user.click(mine().getByText('Budget.xlsx'))
    await user.click(mine().getByRole('button', { name: 'Copy 2 to Office PC' }))
    expect(asked('folders_send')).toEqual([{ to: 'office', path: ['documents'], names: ['Letters', 'Budget.xlsx'] }])
    await waitFor(() => expect(mine().getByRole('checkbox', { name: 'Letters on this PC' })).not.toBeChecked())

    await user.click(theirs().getByRole('button', { name: 'Documents on Office PC' }))
    await user.click(await theirs().findByRole('checkbox', { name: 'All on Office PC' }))
    await user.click(theirs().getByRole('button', { name: 'Copy 7 to this PC' }))
    expect(asked('folders_get')).toEqual([{ device: 'office', path: ['documents'], names: shown.documents.map(({ name }) => name) }])
    expect(await screen.findByRole('region', { name: 'Files on their way' })).toHaveTextContent('from Office PC')
    expect(new Set(calls.map(([name]) => name).filter(name => name.startsWith('folders')))).toEqual(new Set(['folders_list', 'folders_send', 'folders_get']))
  })

  it('says how much is chosen and changes with the marks and known speed', async () => {
    const { user, deliver } = await open()
    await user.click(mine().getByRole('button', { name: 'Documents on this PC' }))
    await user.click(await mine().findByRole('checkbox', { name: 'Budget.xlsx on this PC' }))
    expect(mine().getByText('1 file, 48 KB')).toBeVisible()

    await act(() => deliver({ jobs: [job({ size: 2e6, bytes: 1e6, left: 50 })] }))
    expect(mine().getByText('1 file, 48 KB, less than a minute')).toBeVisible()
    await user.click(mine().getByRole('checkbox', { name: 'Garden plan.pdf on this PC' }))
    expect(mine().getByText('2 files, 2.1 MB, about 2 minutes')).toBeVisible()
    await user.click(mine().getByRole('checkbox', { name: 'Letters on this PC' }))
    expect(mine().getByText('1 folder and 2 files')).toBeVisible()
    expect(mine().queryByText(/1 folder and 2 files,/)).toBeNull()

    await user.click(mine().getByRole('checkbox', { name: 'Letters on this PC' }))
    await user.click(mine().getByRole('checkbox', { name: 'Budget.xlsx on this PC' }))
    await user.click(mine().getByRole('checkbox', { name: 'Garden plan.pdf on this PC' }))
    expect(mine().queryByText('2 files, 2.1 MB, about 2 minutes')).toBeNull()
    expect(mine().getByRole('button', { name: 'Copy to Office PC' })).toBeDisabled()
  })

  it('forget what was chosen when somebody goes on', async () => {
    const { user } = await open()
    await user.click(mine().getByRole('button', { name: 'Documents on this PC' }))
    await user.click(await mine().findByRole('checkbox', { name: 'Budget.xlsx on this PC' }))
    await user.click(mine().getByRole('button', { name: 'Open Letters on this PC' }))
    await mine().findByText('Ada.docx')
    expect(mine().getByRole('button', { name: 'Copy to Office PC' })).toBeDisabled()
  })

  it('say why, and try again', async () => {
    const { user, answers } = await open()
    const good = answers.folders_list
    answers.folders_list = args => { if (args.device) throw 'Office PC is locked. Unlock it there to see its folders.'; return good(args) }
    await user.click(theirs().getByRole('button', { name: 'Documents on Office PC' }))
    expect(await theirs().findByRole('alert')).toHaveTextContent('Office PC is locked.')
    expect(names(mine())).toContain('Documents')
    answers.folders_list = good
    await user.click(theirs().getByRole('button', { name: 'Try again on Office PC' }))
    expect(await theirs().findByText('Budget.xlsx')).toBeVisible()
    answers.folders_get = () => { throw 'NodeDesk has no access to this folder.' }
    await user.click(theirs().getByText('Budget.xlsx'))
    await user.click(theirs().getByRole('button', { name: 'Copy 1 to this PC' }))
    expect(await screen.findByText('NodeDesk has no access to this folder.')).toBeVisible()
    expect(theirs().getByRole('checkbox', { name: 'Budget.xlsx on Office PC' })).toBeChecked()
  })

  it('get nothing while connections to this PC are off', async () => {
    const { user, asked } = await open({ access: false })
    await user.click(theirs().getByRole('button', { name: 'Documents on Office PC' }))
    await user.click(await theirs().findByText('Budget.xlsx'))
    await user.click(theirs().getByRole('button', { name: 'Copy 1 to this PC' }))
    expect(theirs().getByRole('status')).toHaveTextContent('Connections to this PC are off')
    expect(asked('folders_get')).toEqual([])
  })

  it('are read again when something has arrived, and show what is empty or too much', async () => {
    const { user, answers, deliver } = await open()
    answers.folders_list = () => ({ items: [], more: false })
    await user.click(mine().getByRole('button', { name: 'Downloads on this PC' }))
    expect(await mine().findByText('This folder is empty.')).toBeVisible()
    answers.folders_list = () => ({ items: [{ name: 'New.txt', size: 5, time: 0 }], more: true })
    await act(() => deliver({ past: [past({ out: false })] }))
    expect(await mine().findByText('New.txt')).toBeVisible()
    expect(mine().getByText('Only the first 5,000 are shown.')).toBeVisible()
  })

  it('can be used with the keyboard', async () => {
    const { user } = await open()
    mine().getByRole('button', { name: 'Desktop on this PC' }).focus()
    await user.keyboard('{ArrowDown}{Enter}')
    await mine().findByText('Budget.xlsx')
    await user.keyboard('{ArrowDown}')
    expect(mine().getByRole('button', { name: 'Open Letters on this PC' })).toHaveFocus()
    await user.keyboard('{End} ')
    expect(mine().getByRole('button', { name: 'Copy 1 to Office PC' })).toBeEnabled()
    await user.keyboard('{Escape}')
    expect(title()).toHaveTextContent('Your devices')
  })

  it('go away with the PC', async () => {
    const { change } = await open()
    await act(() => change({ devices: [] }))
    expect(title()).toHaveTextContent('Your devices')
  })
})
