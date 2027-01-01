import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { ReactNode } from 'react'
import App from './App'
import { HOUR } from './signin/access'

vi.mock('@desktop/pages/Viewer', () => ({
  default: ({ pc, browser, tabs }: { pc: { name: string }; browser: boolean; tabs: ReactNode }) => (
    <>{tabs}<div data-testid="viewer">{pc.name}: {browser ? 'browser' : 'native'}</div></>
  ),
}))

describe('pages', () => {
  it('warns before sign-in and says when it is not set up', async () => {
    const access = { configured: false, yes: vi.fn() }
    const user = userEvent.setup()
    render(<App access={access} read={() => Promise.resolve([])} />)
    expect(screen.getByText(/Whoever controls this computer can see your screen and what you type/)).toBeInTheDocument()
    expect(screen.getByText('This page is not ready yet.')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Sign in with Google' }))
    expect(access.yes).not.toHaveBeenCalled()
  })

  it('signs in, shows PCs, opens the browser viewer, and signs out', async () => {
    const access = { configured: true, yes: vi.fn(() => Promise.resolve({ token: 'secret', until: Date.now() + HOUR })) }
    const read = vi.fn(() => Promise.resolve([{ id: 'a'.repeat(64), name: 'Office PC' }]))
    const user = userEvent.setup()
    render(<App access={access} read={read} />)
    await user.click(screen.getByRole('button', { name: 'Sign in with Google' }))
    expect(await screen.findByText('Office PC')).toBeInTheDocument()
    expect(read).toHaveBeenCalledWith('secret')
    await user.click(screen.getByRole('button', { name: /Office PC/ }))
    expect(screen.getByTestId('viewer')).toHaveTextContent('Office PC: browser')
    await user.click(screen.getByRole('button', { name: 'Your PCs' }))
    expect(screen.queryByTestId('viewer')).not.toBeInTheDocument()
    await user.click(await screen.findByRole('button', { name: /Office PC/ }))
    await user.click(screen.getByRole('button', { name: 'Sign out' }))
    expect(screen.getByRole('button', { name: 'Sign in with Google' })).toBeInTheDocument()
    expect(screen.queryByTestId('viewer')).not.toBeInTheDocument()
  })
})
