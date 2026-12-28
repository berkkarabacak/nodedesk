import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { emit } from '@tauri-apps/api/event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pretend, usual, type Args } from '../dev/pretend'
import type { Files, HelperLine, HelperState, Link, ScreenState, ToHost, ToViewer, Why } from '../lib/remote'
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
let native: ReturnType<typeof pretend>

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
  native = pretend(usual, args => {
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
    const states: [ScreenState, string][] = [['locked', 'Office is locked or Windows asks for permission.'], ['off', 'Office has no screen to show right now. If it is a laptop with a closed lid, open the lid or connect a monitor.']]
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

  it('says why a click did not arrive, and says it again', async () => {
    show()
    await connect()
    const sentence = /in this window, because its program runs as administrator/
    const refuse = (all: boolean) => message({ t: 'admin', all })
    await refuse(false)
    expect(screen.getByText(sentence)).toBeVisible()
    await act(() => new Promise(done => setTimeout(done, 6100)))
    expect(screen.queryByText(sentence)).toBeNull()
    await refuse(false)
    expect(screen.getByText(sentence)).toBeVisible()
    await refuse(true)
    expect(screen.getByText(/Someone at the PC has to close it/)).toBeVisible()
  }, 15_000)

  describe('and its helper', () => {
    const now = (state: HelperState) => message({ t: 'helper', state })
    const say = (who: HelperLine['who'], text: string) => message({ t: 'helperLine', who, text })
    const button = (name: string) => screen.getByRole('button', { name })
    const input = () => screen.getByRole('textbox', { name: 'What the helper should do' })
    const orders = () => sent.flatMap(message => (message.t === 'helper' ? [message.order] : []))

    it('has no button for it if it is older', async () => {
      const { user } = show()
      await connect()
      expect(screen.queryByRole('button', { name: 'AI helper' })).toBeNull()
      await now('off')
      await user.click(button('AI helper'))
      expect(screen.getByText('The helper is turned off on Office. Turn it on in NodeDesk there, under Settings.')).toBeVisible()
      expect(screen.queryByRole('textbox', { name: 'What the helper should do' })).toBeNull()
    })

    it('does what the person wants, and asks', async () => {
      const { user } = show()
      await connect()
      await now('ready')
      await user.click(button('AI helper'))
      expect(screen.getByText(/^Say what you want done on Office\./)).toBeVisible()
      expect(input()).toHaveFocus()
      await user.type(input(), 'Open the letter{Shift>}{Enter}{/Shift}and send it{Enter}')
      expect(input()).toHaveValue('')
      expect(orders()).toEqual([{ k: 'say', text: 'Open the letter\nand send it' }])
      await say('person', 'Open the letter\nand send it')
      await now('working')
      await say('step', 'Clicks')
      expect(screen.queryByText(/^Say what you want done/)).toBeNull()
      expect(screen.getByRole('log')).toHaveTextContent('Open the letter and send itClicks')
      expect(screen.getByText('Working…')).toBeVisible()
      expect(screen.queryByRole('button', { name: 'Yes' })).toBeNull()
      await say('helper', 'Shall I send it?')
      await say('step', 'This cost about 2 US cents.')
      await now('ready')
      await user.click(button('Yes'))
      expect(orders()).toHaveLength(2)
      expect(orders()[1]).toEqual({ k: 'say', text: 'Yes' })
    })

    it('can be stopped even if the rest is closed, which opens again at the end', async () => {
      const { user } = show()
      await connect()
      await now('working')
      await say('step', 'Types “Dear Ada”')
      expect(screen.getByText('AI helper: Types “Dear Ada”')).toBeVisible()
      await user.click(button('Stop'))
      expect(orders()).toEqual([{ k: 'stop' }])
      expect(field()).toHaveFocus()
      await now('paused')
      expect(screen.getByText('AI helper: Paused, so that you can use Office yourself.')).toBeVisible()
      await user.click(button('Show'))
      await user.click(button('Continue'))
      expect(orders()[1]).toEqual({ k: 'go' })
      await now('working')
      await user.click(button('Close'))
      expect(field()).toHaveFocus()
      expect(screen.queryByRole('log')).toBeNull()
      await say('helper', 'It is done.')
      await now('ready')
      expect(screen.getByRole('log')).toHaveTextContent('It is done.')
      expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull()
    })

    it('gets the words, and not the PC, when the connection comes back while somebody writes', async () => {
      const { user } = show()
      await connect()
      await now('ready')
      await user.click(button('AI helper'))
      await user.type(input(), 'Open')
      await link({ state: 'reconnecting' })
      await user.type(input(), ' it{Enter}')
      expect(input()).toHaveValue('Open it')
      await link({ state: 'connected' })
      expect(input()).toHaveFocus()
      await user.keyboard('{Enter}')
      expect(orders()).toEqual([{ k: 'say', text: 'Open it' }])
      await user.keyboard('{Escape}')
      expect(field()).toHaveFocus()
    })
  })

  describe('and files', () => {
    const files = (more: Partial<Files> = {}) => act(async () => last().events.onmessage({
      e: 'files', job: 'send', state: 'moving', name: 'a.txt', nth: 1, count: 1, bytes: 1, size: 4, ...more,
    } as { e: 'files' } & Files))
    const asked = (command: string) => native.calls.filter(([name]) => name === command).map(([, args]) => args)
    const welcome = () => message({ t: 'welcome', displays, display: 1, files: true })
    const offer: ToViewer = { t: 'files', offer: 7, files: [{ name: 'report.pdf', size: 2_000_000 }] }

    it('has no button for them if it is older', async () => {
      show()
      await connect()
      expect(screen.queryByRole('button', { name: 'Send files' })).toBeNull()
      await welcome()
      expect(screen.getByRole('button', { name: 'Send files' })).toBeVisible()
    })

    it('gets those that the person chooses or drops, and the keyboard stays with it', async () => {
      const { user } = show()
      await connect()
      await welcome()
      native.answers.computer_pick = () => { throw 'Only the first 500 files.' }
      await user.click(screen.getByRole('button', { name: 'Send files' }))
      expect(await screen.findByText('Only the first 500 files.')).toBeVisible()
      await act(() => emit('tauri://drag-enter', { paths: ['C:\\a.txt'], position: { x: 1, y: 1 } }))
      expect(screen.getByText('Let go to send the files to Office.')).toBeVisible()
      await act(() => emit('tauri://drag-drop', { paths: ['C:\\a.txt'], position: { x: 1, y: 1 } }))
      expect(asked('computer_give')).toEqual([{ paths: ['C:\\a.txt'] }])
      expect(screen.queryByText(/^Let go/)).toBeNull()
      expect(screen.queryByText('Only the first 500 files.')).toBeNull()
      await files()
      expect(screen.getByText('Sending a.txt…')).toBeVisible()
      expect(screen.getByRole('progressbar')).toHaveAttribute('value', '25')
      await user.click(screen.getByRole('button', { name: 'Cancel' }))
      expect(asked('computer_stop')).toEqual([{ job: 'send' }])
      expect(field()).toHaveFocus()
      await files({ state: 'failed', why: 'cancelled' } as Partial<Files>)
      expect(screen.queryByText(/a\.txt/)).toBeNull()
    })

    it('says once that files can be dropped, and not before there is a picture', async () => {
      const { user, unmount } = show()
      await waitFor(() => expect(connections).toHaveLength(1))
      await link({ state: 'connecting' })
      await link({ state: 'connected' })
      await welcome()
      const hint = 'You can drop files here to send them.'
      expect(asked('files_hint')).toHaveLength(0)
      await picture()
      expect(await screen.findByText(hint)).toBeVisible()
      await user.click(screen.getByRole('button', { name: 'Dismiss' }))
      expect(screen.queryByText(hint)).toBeNull()
      expect(field()).toHaveFocus()
      unmount()
      connections = []
      show()
      await connect()
      await welcome()
      await waitFor(() => expect(asked('files_hint')).toHaveLength(2))
      expect(screen.queryByText(hint)).toBeNull()
    })

    it('needs no hint any more once files were sent', async () => {
      const { user } = show()
      await connect()
      await welcome()
      expect(await screen.findByText(/^You can drop files/)).toBeVisible()
      await user.click(screen.getByRole('button', { name: 'Send files' }))
      expect(screen.queryByText(/^You can drop files/)).toBeNull()
    })

    it('offers what was copied there, and nothing moves before the person wants it', async () => {
      native.answers.files_hint = () => false
      const { user } = show()
      await connect()
      await welcome()
      await message(offer)
      expect(screen.getByText('report.pdf, 2 MB')).toBeVisible()
      expect(asked('computer_save')).toEqual([])
      await user.click(screen.getByRole('button', { name: 'Save' }))
      expect(asked('computer_save')).toEqual([{ offer: 7 }])
      expect(screen.queryByText('report.pdf, 2 MB')).toBeNull()
      await files({ job: 'save', state: 'done', name: 'report.pdf' })
      expect(screen.getByText('report.pdf is in your Downloads folder.')).toBeVisible()
      await user.click(screen.getByRole('button', { name: 'Open folder' }))
      expect(asked('files_open')).toHaveLength(1)
      await user.click(screen.getByRole('button', { name: 'Dismiss' }))
      expect(screen.queryByText(/report/)).toBeNull()
      await message({ ...offer, offer: 8, folders: true })
      expect(screen.getByText('Folders do not work yet. Pack them into a zip file first.')).toBeVisible()
      await user.click(screen.getByRole('button', { name: 'Dismiss' }))
      expect(screen.queryByText(/report/)).toBeNull()
    })
  })
})
