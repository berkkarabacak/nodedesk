import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import Personal, { type Account } from './Personal'
import RemoteDesktop from './RemoteDesktop'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./lib/api', () => ({
  api: { getAppInfo: async () => ({ hostName: 'This PC' }) },
  onEvent: async () => () => {},
}))

const pc = { name: 'Work laptop', id: 'stable-id', address: '100.70.1.2', paired: false, online: true }
const account: Account = {
  state: 'Running', localId: 'local-id', email: 'user@example.org', managedHost: false,
  hosting: false, running: false, keepAwake: false,
  devices: [pc, { ...pc, id: 'offline', name: 'Offline PC', online: false }],
}
const props = { disabled: false, onBusyChange: vi.fn() }
const card = () => within(screen.getByRole('region', { name: 'RDP connection' }))
const launch = () => card().getByRole('button', { name: 'Open Remote Desktop' })
const mic = () => card().getByLabelText('Use my microphone')
const clip = () => card().getByLabelText('Share clipboard')
const expand = () => card().getByRole('button', { name: 'Windows Remote Desktop' })

beforeEach(() => {
  localStorage.clear()
  invoke.mockReset().mockImplementation(async (name: string) => {
    if (name === 'personal_status') return { ...account, state: 'Missing', localId: '', devices: [] }
    if (name === 'sharing_status') return { phase: 'idle', cable: false }
  })
})

describe('Windows Remote Desktop', () => {
  it('can open a direct connection before any account or component setup', async () => {
    const user = userEvent.setup()
    render(<Personal onSupport={vi.fn()} onAdvanced={vi.fn()}/>)
    await screen.findByText('Install Tailscale & sign in')
    expect(expand()).toHaveAttribute('aria-expanded', 'true')
    expect(launch()).toBeDisabled()
    expect(mic()).not.toBeChecked()
    expect(clip()).not.toBeChecked()
    await user.type(card().getByLabelText('PC name or private IP'), '192.168.1.5')
    await user.click(mic())
    await user.click(clip())
    expect(card().getByText(/existing clipboard contents and files/)).toBeInTheDocument()
    await user.click(launch())
    expect(invoke).toHaveBeenCalledWith('rdp_connect', {
      target: { kind: 'direct', value: '192.168.1.5' }, microphone: true, clipboard: true,
    })
    expect(invoke.mock.calls.map(([name]) => name)).not.toContain('personal_login')
    expect(invoke.mock.calls.map(([name]) => name)).not.toContain('personal_enable')
    expect(invoke.mock.calls.map(([name]) => name)).not.toContain('sharing_offer')
    expect(mic()).not.toBeChecked()
    expect(clip()).not.toBeChecked()
    expect(localStorage.length).toBe(0)
  })

  it('accepts an online account PC by stable ID without requiring a Sunshine pairing', async () => {
    const user = userEvent.setup()
    render(<RemoteDesktop {...props} account={account}/>)
    expect(expand()).toHaveAttribute('aria-expanded', 'false')
    await user.click(expand())
    expect(card().queryByText(/Offline PC/)).toBeNull()
    await user.click(clip())
    await user.selectOptions(card().getByLabelText('Remote Desktop computer'), pc.id)
    expect(clip()).not.toBeChecked()
    await user.click(mic())
    await user.click(launch())
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('rdp_connect', {
      target: { kind: 'personal', value: pc.id }, microphone: true, clipboard: false,
    })
  })

  it('remembers only a direct PC on request and forgets it on demand', async () => {
    const user = userEvent.setup()
    const first = render(<RemoteDesktop {...props}/>)
    await user.type(card().getByLabelText('PC name or private IP'), 'LAPTOP')
    await user.click(card().getByLabelText('Remember this PC'))
    await user.click(clip())
    await user.click(launch())
    first.unmount()
    render(<RemoteDesktop {...props}/>)
    expect(card().getByLabelText('PC name or private IP')).toHaveValue('LAPTOP')
    expect(clip()).not.toBeChecked()
    expect(mic()).not.toBeChecked()
    await user.click(card().getByLabelText('Remember this PC'))
    expect(localStorage.length).toBe(0)
  })

  it('blocks launches during other work and keeps settings separate from hosting changes', async () => {
    const user = userEvent.setup()
    const view = render(<RemoteDesktop {...props}/>)
    await user.type(card().getByLabelText('PC name or private IP'), 'WORK-PC')
    view.rerender(<RemoteDesktop {...props} disabled/>)
    expect(launch()).toBeDisabled()
    expect(mic()).toBeDisabled()
    view.rerender(<RemoteDesktop {...props}/>)
    await user.click(card().getByRole('button', { name: /Remote Desktop settings/ }))
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('rdp_settings')
  })

  it('does not save failed targets or retry a rejected mic request', async () => {
    const user = userEvent.setup()
    render(<RemoteDesktop {...props}/>)
    await user.type(card().getByLabelText('PC name or private IP'), 'invalid')
    await user.click(card().getByLabelText('Remember this PC'))
    await user.click(mic())
    invoke.mockRejectedValueOnce('Windows Remote Desktop unavailable')
    await user.click(launch())
    await waitFor(() => expect(card().getByRole('alert')).toHaveTextContent('Windows Remote Desktop unavailable'))
    expect(mic()).not.toBeChecked()
    expect(localStorage.length).toBe(0)
    expect(invoke).toHaveBeenCalledTimes(1)
  })
})
