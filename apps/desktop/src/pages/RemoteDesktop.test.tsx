import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it } from 'vitest'
import { pretend } from '../dev/pretend'
import RemoteDesktop from './RemoteDesktop'

let pc: ReturnType<typeof pretend>
const show = () => render(<RemoteDesktop onBack={() => {}} />)
const address = () => screen.getByLabelText('Name or address of the PC')
const remember = () => screen.getByLabelText('Remember this PC')
const microphone = () => screen.getByLabelText('Use my microphone there')
const clipboard = () => screen.getByLabelText('Share the clipboard')
const open = () => screen.getByRole('button', { name: 'Open Remote Desktop' })
const asked = () => pc.calls.filter(([name]) => name !== 'rdp_remembered')

beforeEach(() => {
  pc = pretend()
})

describe('Windows Remote Desktop', () => {
  it('shares only what was chosen, and only once', async () => {
    const user = userEvent.setup()
    show()
    expect(open()).toBeDisabled()
    expect(microphone()).not.toBeChecked()
    expect(clipboard()).not.toBeChecked()
    await user.type(address(), ' 192.168.1.5 ')
    await user.click(microphone())
    await user.click(clipboard())
    expect(screen.getByText(/also files and what was copied before/)).toBeVisible()
    await user.click(open())
    expect(asked()).toEqual([['rdp_connect', { target: { kind: 'direct', value: '192.168.1.5' }, microphone: true, clipboard: true }]])
    expect(await screen.findByRole('status')).toHaveTextContent('Remote Desktop is open.')
    expect(microphone()).not.toBeChecked()
    expect(clipboard()).not.toBeChecked()
    expect(asked()).toHaveLength(1)
  })

  it('remembers a PC only when asked and forgets it at once', async () => {
    const user = userEvent.setup()
    const first = show()
    await user.type(address(), 'LAPTOP')
    await user.click(remember())
    await user.click(open())
    await screen.findByRole('status')
    first.unmount()
    show()
    await waitFor(() => expect(address()).toHaveValue('LAPTOP'))
    expect(remember()).toBeChecked()
    await user.click(remember())
    expect(asked().at(-1)).toEqual(['rdp_remember', { pc: null }])
  })

  it('does not remember a PC that could not be opened', async () => {
    const user = userEvent.setup()
    pc.answers.rdp_connect = () => { throw 'No private address found. Check the PC name or enter its private IPv4 address.' }
    show()
    await user.type(address(), 'nowhere')
    await user.click(remember())
    await user.click(microphone())
    await user.click(open())
    expect(await screen.findByRole('alert')).toHaveTextContent('No private address found.')
    expect(microphone()).not.toBeChecked()
    expect(asked().map(([name]) => name)).toEqual(['rdp_connect'])
  })

  it('opens the settings of Windows', async () => {
    const user = userEvent.setup()
    show()
    await user.click(screen.getByRole('button', { name: 'Remote Desktop settings of this PC' }))
    expect(asked().map(([name]) => name)).toEqual(['rdp_settings'])
  })
})
