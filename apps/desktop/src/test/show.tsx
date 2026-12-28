import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect } from 'vitest'
import App from '../App'
import { pretend, usual } from '../dev/pretend'
import type { Remote } from '../lib/remote'

/** Opens the window on a PC in this state. */
export async function show(state: Partial<Remote> = {}) {
  const pc = pretend({ ...usual, ...state })
  const view = render(<App />)
  // The title takes the focus a moment after it is there. Before that, a test could lose its own.
  await waitFor(() => expect(screen.getByRole('heading', { level: 1 })).toHaveFocus())
  const asked = (command: string) => pc.calls.filter(([name]) => name === command).map(([, args]) => args)
  return { ...pc, ...view, asked, user: userEvent.setup() }
}
export const button = (name: string | RegExp) => screen.getByRole('button', { name })
export const title = () => screen.getByRole('heading', { level: 1 })
export const list = () => within(screen.getByRole('region', { name: 'Your devices' }))
export const rows = () => list().getAllByRole('listitem').map(row => row.textContent)
