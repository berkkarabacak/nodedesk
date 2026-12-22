import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import Voice from './Voice'

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

let status: { phase: string; message: string } | undefined
const shortcut = { key: 'F9', ctrlKey: true, altKey: true }

beforeEach(() => {
  status = undefined
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === 'voice_status') return status
    if (command === 'voice_start') status = { phase: 'listening', message: 'Ready.' }
    if (command === 'voice_stop') status = { phase: 'idle', message: '' }
  })
})
afterEach(() => { vi.useRealTimers() })

describe('Voice control', () => {
  it('keeps the microphone off while viewing commands and explains what starting does', async () => {
    const user = userEvent.setup()
    const view = render(<Voice/>)
    expect(screen.getByRole('button', { name: 'Start voice control' })).toHaveAccessibleDescription(/default mic/)
    await user.click(screen.getByRole('button', { name: 'Voice commands' }))
    expect(screen.getByText(/Computer choose one/)).toBeVisible()
    expect(screen.getByText(/Documents\/NodeDesk Notes/)).toBeVisible()
    expect(screen.getByText(/remote Windows session/)).toBeVisible()
    view.unmount()
    expect(invoke).not.toHaveBeenCalledWith('voice_start')
    expect(invoke).not.toHaveBeenCalledWith('voice_stop')
  })

  it('starts on request, shows feedback, then releases the mic on Stop', async () => {
    const user = userEvent.setup()
    render(<Voice/>)
    await user.click(screen.getByRole('button', { name: 'Start voice control' }))
    expect(invoke).toHaveBeenCalledWith('voice_start')
    expect(await screen.findByRole('status')).toHaveTextContent('Ready.')
    await user.click(screen.getByRole('button', { name: 'Stop voice control' }))
    expect(invoke).toHaveBeenCalledWith('voice_stop')
    expect(await screen.findByRole('button', { name: 'Start voice control' })).toBeEnabled()
  })

  it('ignores key repeats and unrelated shortcuts, and toggles from this screen', async () => {
    render(<Voice/>)
    fireEvent.keyDown(window, { ...shortcut, repeat: true })
    fireEvent.keyDown(window, { ...shortcut, altKey: false })
    expect(invoke).not.toHaveBeenCalledWith('voice_start')
    fireEvent.keyDown(window, shortcut)
    expect(await screen.findByText('Listening')).toBeVisible()
    fireEvent.keyDown(window, shortcut)
    expect(await screen.findByText('Off')).toBeVisible()
    expect(invoke).toHaveBeenCalledWith('voice_stop')
  })

  it('polls for notes, pause and spoken stop, then ends polling', async () => {
    vi.useFakeTimers()
    status = { phase: 'note', message: 'Note started.' }
    await act(async () => { render(<Voice/>) })
    expect(screen.getByRole('status')).toHaveTextContent('Computer save note')
    status = { phase: 'paused', message: 'Paused.' }
    await act(async () => { await vi.advanceTimersByTimeAsync(1000) })
    expect(screen.getByRole('status')).toHaveTextContent('mic stays on')
    status = { phase: 'idle', message: '' }
    await act(async () => { await vi.advanceTimersByTimeAsync(1000) })
    expect(screen.getByText('Off')).toBeVisible()
    invoke.mockClear()
    await act(async () => { await vi.advanceTimersByTimeAsync(5000) })
    expect(invoke).not.toHaveBeenCalled()
  })

  it('refreshes on focus and stops an active session on leaving the screen', async () => {
    const view = render(<Voice/>)
    status = { phase: 'paused', message: 'Waiting.' }
    fireEvent.focus(window)
    expect(await screen.findByText('Paused · mic on')).toBeVisible()
    view.unmount()
    expect(invoke).toHaveBeenCalledWith('voice_stop')
  })

  it('keeps the Stop button available if the worker fails to stop', async () => {
    const user = userEvent.setup()
    status = { phase: 'listening', message: '' }
    render(<Voice/>)
    const stop = await screen.findByRole('button', { name: 'Stop voice control' })
    invoke.mockRejectedValueOnce('Could not release microphone')
    await user.click(stop)
    expect(await screen.findByRole('alert')).toHaveTextContent('Could not release microphone')
    expect(stop).toBeEnabled()
  })
})
