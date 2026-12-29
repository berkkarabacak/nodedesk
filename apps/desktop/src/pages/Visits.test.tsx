import { act, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Visit } from '../lib/remote'
import { button, show, title } from '../test/show'

const lines = () => within(screen.getByRole('region', { name: 'Past connections' })).queryAllByRole('listitem').map(line => line.textContent)

async function open() {
  const shown = await show()
  await shown.user.click(button('Settings'))
  await shown.user.click(button(/^Past connections/))
  return shown
}

describe('Past connections', () => {
  it('has who used this PC, when, and for how long', async () => {
    const { visit } = await open()
    const at = (day: number, hour: number) => new Date(2025, 2, day, hour, 5).getTime() / 1000
    const one = (more: Partial<Visit>): Visit => ({ id: 'office', name: 'Office PC', from: at(3, 9), until: null, here: false, ...more })
    await act(() => visit([one({ from: at(4, 9), until: at(4, 11) }), one({}), one({ id: 'phone', name: 'My phone', from: at(2, 9), here: true })]))
    expect(lines()).toEqual([
      'Office PC4 March 2025, 09:05, for 2 hours', 'Office PC3 March 2025, 09:05', 'My phoneConnected now, since 2 March 2025, 09:05',
    ])
    expect(screen.getByText('These devices used this PC. The list stays on this PC and ends after 100 lines.')).toBeVisible()
  })

  it('can be cleared, but not of a device that is here', async () => {
    const { user, asked, visit } = await open()
    expect(await screen.findAllByRole('listitem')).toHaveLength(3)
    await user.click(button('Clear'))
    expect(asked('visits_clear')).toHaveLength(1)
    expect(lines()).toHaveLength(1)
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull()
    expect(title()).toHaveFocus()
    await act(() => visit([]))
    expect(screen.getByText('No device has used this PC yet.')).toBeVisible()
    expect(lines()).toEqual([])
  })

  it('says when that went wrong', async () => {
    const { user, answers } = await open()
    answers.visits_clear = () => { throw 'This could not be saved.' }
    await user.click(await screen.findByRole('button', { name: 'Clear' }))
    expect(await screen.findByText('This could not be saved.')).toBeVisible()
    expect(lines()).toHaveLength(3)
  })
})
