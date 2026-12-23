import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import Update from './Update'
import { api, type UpdateStatus } from './lib/api'

let status: UpdateStatus
beforeEach(() => {
  status = { phase: '', version: '', percent: 0 }
  vi.spyOn(api, 'updateStatus').mockImplementation(async () => status)
})
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks() })

describe('Automatic updates', () => {
  it('stays out of the way until there is an update, then shows progress', async () => {
    vi.useFakeTimers()
    render(<Update/>)
    await act(async () => { await vi.advanceTimersByTimeAsync(0) })
    expect(screen.queryByRole('complementary')).toBeNull()
    status = { phase: 'downloading', version: '1.9.1', percent: 40 }
    await act(async () => { await vi.advanceTimersByTimeAsync(15_000) })
    expect(screen.getByRole('status')).toHaveTextContent('Downloading NodeDesk 1.9.1 · 40%')
    expect(screen.queryByRole('button')).toBeNull()
  })

  it('installs right away on request', async () => {
    status = { phase: 'ready', version: '1.9.1', percent: 100 }
    const install = vi.spyOn(api, 'installUpdate').mockResolvedValue()
    render(<Update/>)
    await userEvent.click(await screen.findByRole('button', { name: 'Restart now' }))
    expect(install).toHaveBeenCalledOnce()
    expect(screen.getByRole('button')).toBeDisabled()
  })

  it('explains why it cannot restart and lets the user try again', async () => {
    status = { phase: 'ready', version: '1.9.1', percent: 100 }
    vi.spyOn(api, 'installUpdate').mockRejectedValue('Finish your current session first, then restart to update.')
    render(<Update/>)
    await userEvent.click(await screen.findByRole('button', { name: 'Restart now' }))
    expect(await screen.findByText(/Finish your current session/)).toBeVisible()
    expect(screen.getByRole('button', { name: 'Restart now' })).toBeEnabled()
  })
})
