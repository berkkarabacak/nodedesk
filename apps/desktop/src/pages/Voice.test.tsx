import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pretend } from '../dev/pretend'
import Voice from './Voice'

const shortcut = { key: 'F9', ctrlKey: true, altKey: true }
let pc: ReturnType<typeof pretend>
let status: { phase: string; message: string }
const asked = () => pc.calls.map(([name]) => name)
const show = () => render(<Voice onBack={() => {}} />)

beforeEach(() => {
  status = { phase: 'idle', message: '' }
  pc = pretend()
  Object.assign(pc.answers, {
    voice_status: () => status,
    voice_start: () => { status = { phase: 'listening', message: 'Ready.' } },
    voice_stop: () => { status = { phase: 'idle', message: '' } },
  })
})

describe('Voice control', () => {
  it('keeps the microphone off until it is asked and says what it will do', async () => {
    const view = show()
    expect(screen.getByRole('button', { name: 'Start voice control' })).toHaveAccessibleDescription(/default microphone/)
    expect(screen.getByText(/Computer choose one/)).toBeVisible()
    expect(screen.getByText(/Documents\/NodeDesk Notes/)).toBeVisible()
    view.unmount()
    await act(async () => {})
    expect(new Set(asked())).toEqual(new Set(['voice_status']))
  })

  it('starts, shows what it hears and gives the microphone back', async () => {
    const user = userEvent.setup()
    show()
    await user.click(screen.getByRole('button', { name: 'Start voice control' }))
    expect(await screen.findByRole('status')).toHaveTextContent('Ready.')
    await user.click(screen.getByRole('button', { name: 'Stop voice control' }))
    expect(asked()).toContain('voice_stop')
    expect(await screen.findByRole('button', { name: 'Start voice control' })).toBeEnabled()
  })

  it('listens to its own keys only', async () => {
    show()
    fireEvent.keyDown(window, { ...shortcut, repeat: true })
    fireEvent.keyDown(window, { ...shortcut, altKey: false })
    expect(asked()).not.toContain('voice_start')
    fireEvent.keyDown(window, shortcut)
    expect(await screen.findByText('Listening')).toBeVisible()
    fireEvent.keyDown(window, shortcut)
    expect(await screen.findByText('Off')).toBeVisible()
    expect(asked()).toContain('voice_stop')
  })

  it('follows what was said and is quiet after the end', async () => {
    vi.useFakeTimers()
    status = { phase: 'note', message: 'Note started.' }
    await act(async () => { show() })
    expect(screen.getByRole('status')).toHaveTextContent('Computer save note')
    status = { phase: 'paused', message: 'Paused.' }
    await act(() => vi.advanceTimersByTimeAsync(1000))
    expect(screen.getByRole('status')).toHaveTextContent('microphone stays on')
    status = { phase: 'idle', message: '' }
    await act(() => vi.advanceTimersByTimeAsync(1000))
    expect(screen.getByText('Off')).toBeVisible()
    const before = pc.calls.length
    await act(() => vi.advanceTimersByTimeAsync(5000))
    expect(pc.calls).toHaveLength(before)
  })

  it('gives the microphone back when the page is left', async () => {
    const view = show()
    status = { phase: 'paused', message: 'Waiting.' }
    fireEvent.focus(window)
    expect(await screen.findByText('Paused, microphone on')).toBeVisible()
    view.unmount()
    expect(asked()).toContain('voice_stop')
  })

  it('keeps the button to stop if stopping failed', async () => {
    const user = userEvent.setup()
    status = { phase: 'listening', message: '' }
    pc.answers.voice_stop = () => { throw 'The microphone could not be released.' }
    show()
    const stop = await screen.findByRole('button', { name: 'Stop voice control' })
    await user.click(stop)
    expect(await screen.findByRole('alert')).toHaveTextContent('The microphone could not be released.')
    expect(stop).toBeEnabled()
  })
})
