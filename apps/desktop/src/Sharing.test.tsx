import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import Personal from './Personal'
import Sharing from './Sharing'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./lib/api', () => ({
  api: {
    getAppInfo: async () => ({ hostName: 'Local PC' }),
    headlessStatus: async () => ({ displayCount: 1, vddInstalled: false }),
  },
  onEvent: async () => () => {},
}))

const pc = { name: 'Work PC', id: 'peer-id', address: '100.70.1.2', online: true, paired: true }
const host = {
  state: 'Running', email: 'me@example.org', localId: 'local-id', hosting: true, running: true,
  devices: [pc], managedHost: true, keepAwake: false,
}
const controller = { ...host, hosting: false, active: pc.address }
const idle = { phase: 'idle', session: '', peer: '', controller: false, code: '', clipboard: false, microphone: false, message: '', cable: false }
const review = { ...idle, phase: 'review', session: 'request-1', peer: pc.name, code: '012345', clipboard: true }
const props = { localName: 'Local PC', disabled: false, onActivity: vi.fn() }
let status = idle

beforeEach(() => {
  status = idle
  invoke.mockReset().mockImplementation(async (cmd: string, args?: typeof idle) => {
    switch (cmd) {
      case 'personal_status': return controller
      case 'sharing_status': return status
      case 'sharing_offer':
        status = { ...review, ...args, controller: true, phase: 'waiting' }
        break
      case 'sharing_join': status = review; break
      case 'sharing_approve': status = { ...status, phase: 'active' }; break
      case 'sharing_stop': status = idle; break
    }
  })
})

describe('Session sharing', () => {
  it('offers only explicitly selected features for the active paired PC, and resets after cancellation', async () => {
    const user = userEvent.setup()
    render(<Personal onSupport={vi.fn()} onAdvanced={vi.fn()} />)
    const start = await screen.findByRole('button', { name: 'Start sharing' })
    expect(start).toBeDisabled()
    expect(screen.getByLabelText('Sync text both ways')).not.toBeChecked()
    expect(screen.getByLabelText('Send my microphone')).not.toBeChecked()
    await user.click(screen.getByLabelText('Send my microphone'))
    expect(screen.getByText(/default microphone/)).toBeInTheDocument()
    expect(invoke).not.toHaveBeenCalledWith('sharing_offer', expect.anything())
    await user.click(start)
    expect(invoke).toHaveBeenCalledWith('sharing_offer', { id: pc.id, clipboard: false, microphone: true })
    expect(await screen.findByText('012345')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Internet support' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Advanced LAN' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Disconnect' })).toBeEnabled()
    await user.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(invoke).toHaveBeenCalledWith('sharing_stop')
    expect(await screen.findByRole('button', { name: 'Start sharing' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Internet support' })).toBeEnabled()
  })

  it('never offers sharing for an offline or unpaired active computer', async () => {
    const view = render(<Sharing {...props} account={controller}/>)
    await screen.findByText('Start sharing')
    for (const change of [{ online: false }, { paired: false }]) {
      view.rerender(<Sharing {...props} account={{ ...controller, devices: [{ ...pc, ...change }] }}/>)
      expect(screen.queryByText('Start sharing')).toBeNull()
    }
  })

  it('allows text alone without VB-CABLE only after matching the request and its digits', async () => {
    const user = userEvent.setup()
    const { rerender } = render(<Sharing {...props} account={host}/>)
    const request = await screen.findByRole('button', { name: 'Review request' })
    expect(request).toBeDisabled()
    await user.selectOptions(screen.getByRole('combobox', { name: 'Requesting computer' }), pc.id)
    await user.click(request)
    expect(invoke).toHaveBeenCalledWith('sharing_join', { id: pc.id })
    expect(await screen.findByText('012345')).toBeInTheDocument()
    expect(screen.getByText(/any secrets/)).toBeInTheDocument()
    const allow = screen.getByRole('button', { name: 'Allow' })
    expect(allow).toBeDisabled()
    await user.click(screen.getByLabelText(/six digits match/))
    expect(allow).toBeEnabled()
    status = { ...review, session: 'request-2', code: '234560' }
    fireEvent.focus(window)
    await screen.findByText('234560')
    expect(allow).toBeDisabled()
    await user.click(screen.getByLabelText(/six digits match/))
    await user.click(allow)
    expect(invoke).toHaveBeenCalledWith('sharing_approve', { session: 'request-2' })
    await screen.findByRole('button', { name: 'Stop sharing' })
    rerender(<Sharing {...props} account={undefined}/>)
    await user.click(screen.getByRole('button', { name: 'Stop sharing' }))
    expect(invoke).toHaveBeenCalledWith('sharing_stop')
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Stop sharing' })).toBeNull())
  })

  it('blocks microphone approval when the receiving PC has no virtual cable', async () => {
    const user = userEvent.setup()
    status = { ...review, microphone: true }
    render(<Sharing {...props} account={host}/>)
    expect(await screen.findByRole('button', { name: 'Allow' })).toBeDisabled()
    expect(screen.getByLabelText(/six digits match/)).toBeDisabled()
    await user.click(screen.getByRole('button', { name: 'Get VB-CABLE' }))
    expect(invoke).toHaveBeenCalledWith('open_cable')
    expect(invoke).not.toHaveBeenCalledWith('sharing_approve', expect.anything())
  })

  it('requires a valid comparison code and stops active sharing on unmount', async () => {
    status = { ...review, microphone: true, cable: true, code: '' }
    const { unmount } = render(<Sharing {...props} account={host}/>)
    expect(await screen.findByRole('button', { name: 'Allow' })).toBeDisabled()
    status = { ...status, phase: 'active' }
    fireEvent.focus(window)
    await screen.findByRole('button', { name: 'Stop sharing' })
    expect(screen.getByText(/CABLE Output/)).toBeInTheDocument()
    unmount()
    expect(invoke).toHaveBeenCalledWith('sharing_stop')
  })
})
