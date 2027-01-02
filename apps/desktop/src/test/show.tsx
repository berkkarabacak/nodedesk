import { fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent, { type UserEvent } from '@testing-library/user-event'
import { expect } from 'vitest'
import App from '../App'
import { pretend, usual } from '../dev/pretend'
import type { Remote } from '../lib/remote'

/** Opens the window on a PC in this state, and the row with the devices that have no card. */
export async function show(state: Partial<Remote> = {}, closed = false) {
  const pc = pretend({ ...usual, ...state })
  const view = render(<App />)
  // The title takes the focus a moment after it is there. Before that, a test could lose its own.
  await waitFor(() => expect(screen.getByRole('heading', { level: 1 })).toHaveFocus())
  const others = screen.queryByRole('button', { name: /^Other (devices|computers)/ })
  if (!closed && others?.getAttribute('aria-expanded') === 'false') {
    fireEvent.click(others)
  }
  const asked = (command: string) => pc.calls.filter(([name]) => name === command).map(([, args]) => args)
  return { ...pc, ...view, asked, user: userEvent.setup() }
}
export const button = (name: string | RegExp) => screen.getByRole('button', { name })
export const title = () => screen.getByRole('heading', { level: 1 })
export const list = () => within(screen.getByRole('region', { name: 'Computers' }))
/** Presses "Send files" in the menu of this device. */
export async function sendTo(user: UserEvent, name: string) {
  await user.click(button(`More for ${name}`))
  await user.click(screen.getByRole('menuitem', { name: 'Send files' }))
}
export const rows = () => list().getAllByRole('listitem').map(row => row.textContent)
