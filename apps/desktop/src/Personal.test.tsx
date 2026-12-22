import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import Personal from './Personal'

const { call } = vi.hoisted(() => ({ call: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: call }))
vi.mock('./lib/api', () => ({
  api: {
    getAppInfo: async () => ({ hostName: 'Local PC' }),
    headlessStatus: async () => ({ displayCount: 1, vddInstalled: false }),
  },
  onEvent: async () => () => {},
}))
const pc = { name: 'Travel laptop', id: 'node-123', paired: true, online: true, address: '100.92.1.2' }
function setup(changes: Record<string, unknown> = {}) {
  const status = { state: 'Running', email: 'me@example.org', devices: [pc], localId: 'here', ...changes }
  call.mockImplementation(async (cmd: string) => {
    if (cmd === 'personal_status') return status
    if (cmd === 'sharing_status') return { phase: 'idle', cable: false }
  })
  render(<Personal onSupport={vi.fn()} onAdvanced={vi.fn()}/>)
  return userEvent.setup()
}

describe('Personal desktops', () => {
  beforeEach(() => { call.mockReset() })

  it('requires a click to approve the official network download', async () => {
    const user = setup({ state: 'Missing' })
    const login = await screen.findByText('Install Tailscale & sign in')
    expect(call).not.toHaveBeenCalledWith('personal_login', expect.anything())
    await user.click(login)
    expect(call).toHaveBeenCalledWith('personal_login', { allowInstall: true })
  })

  it('opens a saved computer with one click using its stable ID', async () => {
    const user = setup()
    await user.click(await screen.findByText('Connect'))
    expect(call).toHaveBeenCalledWith('personal_connect', { id: 'node-123' })
  })

  it('never offers Connect for an unpaired PC or enables it for an offline PC', async () => {
    setup({ devices: [{ ...pc, paired: false }, { ...pc, id: 'other', online: false }] })
    expect(await screen.findByText('Pair')).toBeEnabled()
    expect(screen.getByText('Connect')).toBeDisabled()
  })

  it('lets users review host permissions and cancel without installing Sunshine', async () => {
    const user = setup()
    await user.click(await screen.findByText('Allow access'))
    await user.click(screen.getByText('Cancel'))
    expect(call).not.toHaveBeenCalledWith('personal_enable')
    await user.click(screen.getByText('Allow access'))
    await user.click(screen.getByText('Enable hosting'))
    expect(call).toHaveBeenCalledWith('personal_enable')
  })

  it('requires four digits, preserves leading zeroes and asks before removing clients', async () => {
    const user = setup({ hosting: true, running: true, managedHost: true })
    const field = await screen.findByLabelText('PIN shown on your other PC')
    await user.type(field, '012')
    expect(screen.getByText('Approve pairing')).toBeDisabled()
    await user.type(field, '3')
    await user.click(screen.getByText('Approve pairing'))
    expect(call).toHaveBeenCalledWith('personal_approve', { pin: '0123' })
    await waitFor(() => expect(field).toHaveValue(''))
    await user.click(screen.getByText('Revoke all pairings on this PC'))
    expect(call).not.toHaveBeenCalledWith('personal_revoke')
    await user.click(screen.getByText('Revoke all'))
    expect(call).toHaveBeenCalledWith('personal_revoke')
  })
})
