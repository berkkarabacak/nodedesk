import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { job, pretend, usual } from '../../dev/pretend'
import { Devices } from './Devices'
import type { Move } from './Move'

/** The cards, with this known about the files of each device. */
function show(about: Record<string, ReturnType<Move['about']>>, open: string[] = []) {
  pretend()
  const send = vi.fn(), onOpen = vi.fn(), onFolders = vi.fn(), onWhy = vi.fn()
  const move: Move = { about: ({ id }) => about[id] ?? {}, send, problem: '', dismiss: () => {}, strip: null, list: null, over: null }
  render(<Devices remote={usual} offline={false} find="" move={move} open={open} onOpen={onOpen} onFolders={onFolders} onWhy={onWhy} />)
  return { send, onOpen, onFolders, onWhy, user: userEvent.setup(), cards: screen.getAllByRole('listitem').map(card => card.textContent) }
}

it('says on the card what happens with files, and "Send files" asks for this PC', async () => {
  const { cards, send, onWhy, user } = show({ office: { job: job() } })
  expect(cards[0]).toBe('Office PCOnline · sending 3 of 12 filesConnectSend files')
  await user.click(screen.getByRole('button', { name: 'Send files to Office PC' }))
  expect(send).toHaveBeenCalledExactlyOnceWith(usual.devices[0])
  await user.click(screen.getByRole('button', { name: 'Send files to Living room' }))
  expect(send).toHaveBeenCalledTimes(1)
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('living')
})

it('treats a PC as there while files move to it, also if its last answer is older', async () => {
  const { cards, send, onWhy, user } = show({ living: { job: job() } })
  expect(cards[2]).toBe('Living roomOnline · sending 3 of 12 filesConnectSend files')
  const connect = (name: string) => screen.getByRole('button', { name: `Connect to ${name}` }).className
  expect(connect('Living room')).toBe(connect('Office PC'))
  expect(connect('Travel laptop')).not.toBe(connect('Office PC'))
  await user.click(screen.getByRole('button', { name: 'Send files to Living room' }))
  expect(send).toHaveBeenCalledExactlyOnceWith(usual.devices[2])
  expect(onWhy).not.toHaveBeenCalled()
})

it('shows the folders of a PC that is there, and never those of a phone', async () => {
  const { onFolders, onWhy, user } = show({})
  await user.click(screen.getByRole('button', { name: 'Folders of Office PC' }))
  expect(onFolders).toHaveBeenCalledExactlyOnceWith(usual.devices[0])
  await user.click(screen.getByRole('button', { name: 'Folders of Living room' }))
  expect(onFolders).toHaveBeenCalledTimes(1)
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('living')
  expect(screen.queryByRole('button', { name: 'Folders of My phone' })).toBeNull()
})

it('goes to the tab of a PC that is open already', async () => {
  const { cards, onOpen, user } = show({}, ['office'])
  expect(cards[0]).toBe('Office PCOnlineShowSend files')
  expect(cards[1]).not.toContain('Show')
  await user.click(screen.getByRole('button', { name: 'Show Office PC' }))
  expect(onOpen).toHaveBeenCalledTimes(1)
})

it('sends nothing to an older NodeDesk, but still connects', async () => {
  const { cards, onOpen, onWhy, user } = show({ office: { older: true } })
  expect(cards[0]).toContain('Online, NodeDesk there is older')
  await user.click(screen.getByRole('button', { name: 'Send files to Office PC' }))
  expect(onWhy).toHaveBeenCalledExactlyOnceWith('office')
  await user.click(screen.getByRole('button', { name: 'Connect to Office PC' }))
  expect(onOpen).toHaveBeenCalledTimes(1)
})

it('says on every card whether files that are held over the window can go there', () => {
  const { cards } = show({ office: { held: 'over' }, phone: { held: 'cannot' }, living: { held: 'cannot' }, laptop: { held: 'can' } })
  expect(cards).toEqual([
    'Office PCOnlineLet go to send', 'My phoneUsed today',
    'Living roomOffline · last online yesterdayLiving room is not there at the moment.', 'Travel laptopConnections are turned off thereSend to Travel laptop',
  ])
  expect(screen.queryByRole('button', { name: /^(Connect|Send files)/ })).toBeNull()
})
