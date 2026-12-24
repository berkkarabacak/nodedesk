import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pretend, usual, type Args } from '../dev/pretend'
import type { Link, ScreenState, ToHost, ToViewer, Why } from '../lib/remote'
import Viewer from './Viewer'

// The browser of the tests has no video decoder.
vi.mock('../lib/pictures', () => ({
  Pictures: class {
    constructor(private canvas: HTMLCanvasElement, private tell: { resized(): void }) {}
    take() { Object.assign(this.canvas, { width: 640, height: 400 }); this.tell.resized() }
    restart() {}
    close() {}
  },
}))

const displays = [
  { id: 1, name: 'Screen 1', width: 1920, height: 1200, primary: true },
  { id: 2, name: 'Screen 2', width: 1920, height: 1080, primary: false },
]
const leave = vi.fn()
let connections: Args[]
let sent: ToHost[]

function show(showing = true) {
  const page = (showing: boolean) => <Viewer pc={{ id: 'office', name: 'Office' }} showing={showing} onLeave={leave} />
  const view = render(page(showing))
  return { ...view, showing: (now: boolean) => view.rerender(page(now)), user: userEvent.setup() }
}
const last = () => connections[connections.length - 1]
const link = (state: Link) => act(async () => last().events.onmessage({ e: 'link', ...state }))
const message = (message: ToViewer) => act(async () => last().events.onmessage({ e: 'message', message }))
const picture = () => act(async () => last().media.onmessage(new Uint8Array(20).fill(1).buffer))
const field = () => screen.getByLabelText(/^Screen of Office/)
const card = () => screen.getAllByRole('status')[0]

/** Connects and shows the first picture. */
async function connect() {
  await waitFor(() => expect(connections).toHaveLength(1))
  await link({ state: 'connecting' })
  await link({ state: 'connected' })
  await message({ t: 'welcome', displays, display: 1 })
  await picture()
}

beforeEach(() => {
  leave.mockClear()
  connections = []
  sent = []
  pretend(usual, args => {
    connections.push(args)
    return { take: message => sent.push(message), shown() {}, stop() {} }
  })
})

describe('Another PC', () => {
  it('is shown as soon as there is a picture, and gets the keyboard', async () => {
    show()
    expect(card()).toHaveTextContent('Connecting to Office…')
    await waitFor(() => expect(connections).toHaveLength(1))
    await link({ state: 'connecting' })
    await link({ state: 'connected' })
    expect(card()).toHaveTextContent('Connecting to Office…')
    expect(field()).not.toHaveFocus()
    await picture()
    expect(card()).toBeEmptyDOMElement()
    expect(field()).toHaveFocus()
  })

  it('gets no keys while a sentence covers it', async () => {
    show()
    await connect()
    const states: [ScreenState, string][] = [['locked', 'Office is locked or Windows asks for permission.'], ['off', 'Office has no screen to show right now.']]
    for (const [state, sentence] of states) {
      await message({ t: 'screen', state })
      expect(card()).toHaveTextContent(sentence)
      expect(field()).not.toHaveFocus()
      await message({ t: 'screen', state: 'shown' })
      expect(field()).toHaveFocus()
    }
    await link({ state: 'reconnecting' })
    expect(card()).toHaveTextContent('The connection was lost. Trying again…')
    expect(field()).not.toHaveFocus()
    await waitFor(() => expect(sent).toContainEqual({ t: 'input', event: { k: 'release' } }))
  })

  it('can be tried again after the connection ended', async () => {
    const { user } = show()
    await connect()
    await link({ state: 'ended', why: 'unreachable' })
    expect(card()).toHaveTextContent('Office does not answer.')
    expect(screen.queryByLabelText('Picture')).toBeNull()
    // Somebody was still typing.
    await user.keyboard('ab {Enter}')
    expect(card()).toHaveTextContent('Office does not answer.')
    await user.tab()
    await user.tab()
    expect(screen.getByRole('button', { name: 'Try again' })).toHaveFocus()
    await user.keyboard('{Enter}')
    await waitFor(() => expect(connections).toHaveLength(2))
    expect(card()).toHaveTextContent('Connecting to Office…')
    expect(leave).not.toHaveBeenCalled()
  })

  it('can be tried again after somebody has looked at the accounts', async () => {
    const { user } = show()
    await connect()
    await link({ state: 'ended', why: 'removed' })
    expect(card()).toHaveTextContent('Office does not know this PC. Check that both are signed in with the same Google account.')
    await user.click(screen.getByRole('button', { name: 'Try again' }))
    await waitFor(() => expect(connections).toHaveLength(2))
    await link({ state: 'connecting' })
    await link({ state: 'ended', why: 'removed' })
    await user.click(screen.getByRole('button', { name: 'Back' }))
    expect(leave).toHaveBeenCalled()
  })

  it('is left without a word when the person wanted that', async () => {
    show()
    await connect()
    await link({ state: 'ended', why: 'closed' as Why })
    expect(leave).toHaveBeenCalled()
  })

  it('does as the controls say, and the keyboard stays with it', async () => {
    const { user } = show()
    await connect()
    await user.selectOptions(screen.getByLabelText('Screen'), 'Screen 2')
    await user.selectOptions(screen.getByLabelText('Picture'), 'Less data')
    await user.click(screen.getByRole('button', { name: 'Turn sound off' }))
    await user.click(screen.getByRole('button', { name: 'Turn sound on' }))
    await waitFor(() => expect(sent.filter(message => message.t !== 'input')).toEqual([
      { t: 'display', id: 2 }, { t: 'quality', level: 'saver' }, { t: 'sound', on: false }, { t: 'sound', on: true },
    ]))
    // The PC decides which screen it shows.
    expect(screen.getByLabelText('Screen')).toHaveValue('1')
    await message({ t: 'displays', displays, display: 2 })
    expect(screen.getByLabelText('Screen')).toHaveValue('2')
    await user.click(screen.getByRole('button', { name: 'Leave' }))
    expect(leave).toHaveBeenCalled()
  })

  it('gets the keyboard back from a list that was only looked at', async () => {
    const { user } = show()
    await connect()
    const list = screen.getByLabelText('Picture')
    await user.click(list)
    expect(list).toHaveFocus()
    fireEvent.keyDown(list, { key: 's', code: 'KeyS', keyCode: 83 })
    expect(field()).toHaveFocus()
    // Whoever has no mouse stays in the list.
    act(() => list.focus())
    fireEvent.keyDown(list, { key: 'ArrowDown', code: 'ArrowDown', keyCode: 40 })
    expect(list).toHaveFocus()
  })

  it('does not get the keyboard back while a sentence covers it', async () => {
    const { user } = show()
    await connect()
    await message({ t: 'screen', state: 'off' })
    await user.selectOptions(screen.getByLabelText('Screen'), 'Screen 2')
    expect(field()).not.toHaveFocus()
    await user.selectOptions(screen.getByLabelText('Picture'), 'Less data')
    expect(field()).not.toHaveFocus()
    fireEvent.keyDown(screen.getByRole('button', { name: 'Leave' }), { key: 'Escape', code: 'Escape', keyCode: 27 })
    expect(field()).not.toHaveFocus()
    await message({ t: 'screen', state: 'shown' })
    expect(field()).toHaveFocus()
  })

  it('has no list of screens if it has only one', async () => {
    show()
    await connect()
    await message({ t: 'displays', displays: displays.slice(0, 1), display: 1 })
    expect(screen.queryByLabelText('Screen')).toBeNull()
  })

  it('keeps its controls in full screen for somebody who has only a finger', async () => {
    let whole: Element | null = null
    const change = async (element: Element | null) => {
      whole = element
      document.dispatchEvent(new Event('fullscreenchange'))
    }
    Object.defineProperty(document, 'fullscreenElement', { configurable: true, get: () => whole })
    Element.prototype.requestFullscreen = function () { return change(this) }
    document.exitFullscreen = () => change(null)
    show()
    await connect()
    const press = (name: string, pointerType: string) =>
      fireEvent(screen.getByLabelText(name), Object.assign(new MouseEvent('click', { bubbles: true, cancelable: true }), { pointerType }))
    press('Full screen', 'mouse')
    expect(screen.getByLabelText('Controls')).toHaveAttribute('inert')
    press('Leave full screen', 'mouse')
    press('Full screen', 'touch')
    expect(screen.getByLabelText('Controls')).not.toHaveAttribute('inert')
    press('Leave full screen', 'touch')
    expect(whole).toBeNull()
  })

  it('stops sending pictures while this window is minimised', async () => {
    const { showing } = show()
    await connect()
    showing(false)
    showing(true)
    await waitFor(() => expect(sent).toEqual([{ t: 'pause', on: true }, { t: 'pause', on: false }]))
  })

  it('can be used without a mouse', async () => {
    show()
    await connect()
    fireEvent.keyDown(field(), { key: 'Tab', code: 'Tab', keyCode: 9 })
    expect(screen.getByText('Your keys go to Office. For the controls, press Ctrl+Alt+Home.')).toBeVisible()
    fireEvent.keyDown(field(), { key: 'Home', code: 'Home', keyCode: 36, ctrlKey: true, altKey: true })
    expect(screen.getByRole('button', { name: 'Leave' })).toHaveFocus()
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' })
    expect(field()).toHaveFocus()
    await waitFor(() => expect(sent).toEqual([
      { t: 'input', event: { k: 'key', vk: 9, down: true } }, { t: 'input', event: { k: 'release' } },
    ]))
  })
})
