import { fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { job, pretend, usual } from '../../dev/pretend'
import { sendTo } from '../../test/show'
import { Devices } from './Devices'
import type { Move } from './Move'

/** The cards, with this known about the files of each device. */
function show(about: Record<string, ReturnType<Move['about']>>, open: string[] = []) {
  pretend()
  const send = vi.fn(), onOpen = vi.fn(), onFolders = vi.fn(), onWhy = vi.fn()
  const move: Move = { about: ({ id }) => about[id] ?? {}, send, problem: '', dismiss: () => {}, strip: null, list: null, over: null }
  render(<Devices remote={usual} offline={false} find="" move={move} open={open} onOpen={onOpen} onFolders={onFolders} onWhy={onWhy} />)
  const others = screen.queryByRole('button', { name: /^Other (devices|computers)/, expanded: false })
  if (others) fireEvent.click(others)
  return { send, onOpen, onFolders, onWhy, user: userEvent.setup(), cards: screen.getAllByRole('listitem').map(card => card.textContent) }
}

it('says on the card what happens with files, and "Send files" asks for this PC', async () => {
  const { cards, send, onWhy, user } = show({ office: { job: job() } })
  expect(cards[0]).toBe('Office PCOnline · sending 3 of 12 files')
  await sendTo(user, 'Office PC')
  expect(send).toHaveBeenCalledExactlyOnceWith(usual.devices[0])
  await sendTo(user, 'Living room')
  expect(send).toHaveBeenCalledTimes(1)
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('living')
})

it('treats a PC as there while files move to it, also if its last answer is older', async () => {
  const { cards, send, onWhy, user } = show({ living: { job: job() } })
  expect(cards[1]).toBe('Living roomOnline · sending 3 of 12 files')
  // It has a card, with its folders.
  expect(screen.getByRole('button', { name: 'Folders of Living room' })).toBeVisible()
  expect(screen.queryByRole('button', { name: 'Folders of Travel laptop' })).toBeNull()
  await sendTo(user, 'Living room')
  expect(send).toHaveBeenCalledExactlyOnceWith(usual.devices[2])
  expect(onWhy).not.toHaveBeenCalled()
})

it('shows the folders of a PC that is there, and never those of a phone', async () => {
  const { onFolders, onWhy, user } = show({})
  await user.click(screen.getByRole('button', { name: 'Folders of Office PC' }))
  expect(onFolders).toHaveBeenCalledExactlyOnceWith(usual.devices[0])
  await user.click(screen.getByRole('button', { name: 'More for Living room' }))
  await user.click(screen.getByRole('menuitem', { name: 'Show folders' }))
  expect(onFolders).toHaveBeenCalledTimes(1)
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('living')
  await user.click(screen.getByRole('button', { name: 'More for My phone' }))
  expect(screen.queryByRole('menuitem', { name: 'Show folders' })).toBeNull()
})

it('goes to the tab of a PC that is open already', async () => {
  const { cards, onOpen, user } = show({}, ['office'])
  expect(cards[0]).toBe('Office PCOnline')
  expect(cards[1]).not.toContain('Show')
  await user.click(screen.getByRole('button', { name: 'Show Office PC' }))
  expect(onOpen).toHaveBeenCalledTimes(1)
})

it('sends nothing to an older NodeDesk, but still connects', async () => {
  const { cards, onOpen, onWhy, user } = show({ office: { older: true } })
  expect(cards[0]).toContain('Online, NodeDesk there is older')
  await sendTo(user, 'Office PC')
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('office')
  await user.click(screen.getByRole('button', { name: 'Connect to Office PC' }))
  expect(onOpen).toHaveBeenCalledTimes(1)
})

it('says on every card whether files that are held over the window can go there', () => {
  const { cards } = show({ office: { held: 'over' }, phone: { held: 'cannot' }, living: { held: 'cannot' }, laptop: { held: 'can' } })
  expect(cards).toEqual([
    'Let go to sendOffice PCOnline', 'My phone',
    'Living roomLiving room is not there at the moment.', 'Travel laptopSend to Travel laptop',
  ])
  // The words lie above the card. In a row they take the place of its buttons.
  expect(screen.getAllByRole('button', { name: /^(Connect|Send files)/ }).map(one => one.title)).toEqual(['Connect to Office PC'])
})
