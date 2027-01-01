import { emit } from '@tauri-apps/api/event'
import { mockWindows } from '@tauri-apps/api/mocks'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import App from './App'
import { pretend, usual, type Args } from './dev/pretend'
import type { ToHost } from './lib/remote'
import type { Known } from './lib/session'
import { button, rows, show, title } from './test/show'

// The browser of the tests has no video decoder.
vi.mock('./lib/pictures', () => ({
  Pictures: class {
    constructor(private canvas: HTMLCanvasElement, private tell: { resized(): void }) {}
    take() { Object.assign(this.canvas, { width: 640, height: 400 }); this.tell.resized() }
    restart() {}
    close() {}
  },
}))

type Handing = { tab: number; known: Known | null; pulled: boolean }
const displays = [{ id: 1, name: 'Screen 1', width: 1920, height: 1200, primary: true }]
const picture = () => new Uint8Array(20).fill(1).buffer
let page: Args
let sent: ToHost[]

beforeEach(() => { sent = [] })

/** What the native half does with a connection that changes its window. */
const answers = (pc: { answers: Record<string, unknown> }, there = true) => Object.assign(pc.answers, {
  computer_connect: (args: Args) => void (page = args),
  computer_take: (args: Args) => { page = args; return there },
  computer_send: ({ message }: Args) => void sent.push(message),
  computer_out() {
    if (there) setTimeout(() => page.events.onmessage({ e: 'out' }))
    return there
  },
  computer_hand: () => {},
  computer_disconnect: () => {},
})

/** The window with the tabs, and one PC in it. */
async function tabs(there = true) {
  const pc = await show()
  answers(pc, there)
  await pc.user.click(button('Connect to Office PC'))
  await waitFor(() => expect(pc.asked('computer_connect')).toHaveLength(1))
  await act(async () => {
    page.events.onmessage({ e: 'link', state: 'connecting' })
    page.events.onmessage({ e: 'link', state: 'connected' })
    page.events.onmessage({ e: 'message', message: { t: 'welcome', displays, display: 1, files: true, door: true, microphone: true } })
    page.media.onmessage(picture())
  })
  return pc
}

const tab = () => screen.getByRole('tab', { name: /^Office PC/ })
const handed = (pc: { asked: (command: string) => Record<string, unknown>[] }) => pc.asked('computer_hand') as unknown as Handing[]

describe('A tab', () => {
  it('becomes a window of its own, and its connection goes on', async () => {
    const pc = await tabs()
    fireEvent.contextMenu(tab(), { button: 2 })
    expect(screen.getAllByRole('menuitem').map(line => line.textContent)).toEqual(['Open in its own window', 'Close'])
    await pc.user.click(screen.getByRole('menuitem', { name: 'Open in its own window' }))
    await waitFor(() => expect(handed(pc)).toHaveLength(1))
    const [{ tab: number, known, pulled }] = handed(pc)
    expect([number, pulled]).toEqual([page.tab, false])
    expect(known?.view).toMatchObject({ link: { state: 'connected' }, displays, display: 1, files: true, hears: true, out: false })
    await waitFor(() => expect(screen.queryByRole('tablist')).toBeNull())
    expect(title()).toHaveTextContent('Your devices')
    expect(pc.asked('computer_disconnect')).toEqual([])
    // It sends nothing until the next window is there, and nothing after that.
    expect(sent.filter(({ t }) => t === 'pause')).toEqual([{ t: 'pause', on: true }])
    await act(() => emit('computers-apart', ['office']))
    expect(rows()[0]).toBe('Office PCOnlineShowSend files')
    await pc.user.click(button('Show Office PC'))
    expect(pc.asked('computer_window')).toEqual([{ id: 'office', name: 'Office PC' }])
    expect(screen.queryByRole('tablist')).toBeNull()
  })

  it('has the same in the menu of its bar', async () => {
    const pc = await tabs()
    await pc.user.click(button('More'))
    await pc.user.click(button('Open in its own window'))
    await waitFor(() => expect(handed(pc)).toHaveLength(1))
  })

  it('can be pulled out, but not by a small movement', async () => {
    const pc = await tabs()
    const pull = (x: number, y: number) => {
      fireEvent.pointerDown(tab(), { button: 0, buttons: 1, clientX: 10, clientY: 10 })
      // The pointer may be anywhere by then.
      fireEvent.pointerMove(document.body, { buttons: 1, clientX: x, clientY: y })
      fireEvent.pointerUp(document.body, { clientX: x, clientY: y })
    }
    pull(14, 14)
    pull(60, 30)
    expect(pc.asked('computer_out')).toEqual([])
    pull(60, 200)
    await waitFor(() => expect(handed(pc).map(({ pulled }) => pulled)).toEqual([true]))
  })

  it('without a connection makes a new one in its window', async () => {
    const pc = await tabs(false)
    await act(async () => page.events.onmessage({ e: 'link', state: 'ended', why: 'off' }))
    fireEvent.contextMenu(screen.getByRole('tab', { name: /^Office PC/ }), { button: 2 })
    await pc.user.click(screen.getByRole('menuitem', { name: 'Open in its own window' }))
    await waitFor(() => expect(handed(pc)).toEqual([{ tab: page.tab, known: null, pulled: false }]))
    await waitFor(() => expect(screen.queryByRole('tablist')).toBeNull())
  })
})

describe('The window with the tabs', () => {
  it('takes a PC back and goes on with its connection', async () => {
    const pc = await show()
    answers(pc)
    let waiting = [{ tab: 7, id: 'office', name: 'Office PC', handed: true }]
    pc.answers.computers_back = () => waiting.splice(0)
    await act(() => emit('computers-back'))
    expect(tab()).toHaveAttribute('aria-selected', 'true')
    await waitFor(() => expect(pc.asked('computer_take').map(({ tab }) => tab)).toEqual([7]))
    expect(pc.asked('computer_connect')).toEqual([])
    waiting = []
    await act(() => emit('computers-back'))
    expect(screen.getAllByRole('tab')).toHaveLength(2)
  })

  it('opens PCs in windows if somebody wants that', async () => {
    const pc = await show()
    await act(() => pc.choose({ windows: true }))
    await pc.user.click(button('Connect to Office PC'))
    expect(pc.asked('computer_window')).toEqual([{ id: 'office', name: 'Office PC' }])
    expect(screen.queryByRole('tablist')).toBeNull()
  })

  it('goes on to the other windows with the keys', async () => {
    const pc = await tabs()
    const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key, code: key, ctrlKey: true, altKey: true })
    // Every PC has the list in its own bar, and only one of them can be used.
    const front = () => screen.getAllByRole('tab', { selected: true }).find(one => !one.closest('[inert]'))!.ariaLabel
    await act(() => emit('computers-apart', ['living']))
    press('PageDown')
    expect([front(), pc.asked('window_step')]).toEqual(['Office PC', [{ by: 1 }]])
    await act(() => emit('window-step', 1))
    expect(front()).toBe('Home')
    press('PageDown')
    expect(front()).toBe('Office PC')
    press('PageUp')
    press('PageUp')
    expect(pc.asked('window_step')).toEqual([{ by: 1 }, { by: -1 }])
    await act(() => emit('window-step', -1))
    expect(front()).toBe('Office PC')
  })
})

/** A window with only this PC. */
async function own(more: Partial<Known['view']> | null, there = true) {
  const pc = pretend(usual)
  mockWindows('pc-7')
  answers(pc, there)
  pc.answers.window_about = () => ({ tab: 7, id: 'office', name: 'Office', handed: more !== null })
  render(<App />)
  const asked = (command: string) => pc.calls.filter(([name]) => name === command).map(([, args]) => args)
  await waitFor(() => expect(asked(more ? 'computer_take' : 'computer_connect')).toHaveLength(1))
  if (more && there) {
    const { beginning } = await import('./lib/session')
    const view = { ...beginning, link: { state: 'connected' as const }, displays, display: 1, files: true, door: true, ...more }
    await act(async () => {
      page.events.onmessage({ e: 'in', known: { view, shape: null } })
      page.media.onmessage(picture())
    })
  }
  return { ...pc, asked, user: userEvent.setup() }
}

describe('A window with one PC', () => {
  it('goes on where the tab was', async () => {
    const pc = await own({ talks: true, hears: true })
    expect(screen.queryByRole('tablist')).toBeNull()
    expect(screen.getByLabelText(/^Screen of Office PC/)).toHaveFocus()
    // The title is what the taskbar and Alt+Tab show.
    await waitFor(() => expect(pc.asked('plugin:window|set_title').at(-1)).toMatchObject({ value: 'Office PC · NodeDesk' }))
    const first = sent.findIndex(({ t }) => t === 'pause')
    expect(sent.slice(first).filter(({ t }) => t === 'pause' || t === 'needKey').slice(0, 2)).toEqual([{ t: 'pause', on: false }, { t: 'needKey' }])
    expect(sent.filter(({ t }) => t === 'pause').at(-1)).toEqual({ t: 'pause', on: false })
    expect(within(screen.getByRole('navigation')).getByText('Office PC')).toBeVisible()
  })

  it('begins by itself where there was no tab, or nothing to go on with', async () => {
    const pc = await own(null)
    expect(pc.asked('computer_connect')).toMatchObject([{ tab: 7, id: 'office' }])
  })

  it('makes a new connection if the old one is gone meanwhile', async () => {
    const pc = await own({}, false)
    await waitFor(() => expect(pc.asked('computer_connect')).toMatchObject([{ tab: 7, id: 'office' }]))
  })

  it('goes back into the tabs, to the start page and to the next window', async () => {
    const pc = await own({})
    await pc.user.click(button('All devices'))
    expect(pc.asked('window_home')).toHaveLength(1)
    screen.getByLabelText(/^Screen of/).focus()
    fireEvent.keyDown(document.activeElement!, { key: 'PageDown', ctrlKey: true, altKey: true })
    expect(pc.asked('window_step')).toEqual([{ by: 1 }])
    await pc.user.click(button('Put back into the tabs'))
    await waitFor(() => expect(handed(pc as never)).toMatchObject([{ tab: 7, known: { view: { files: true } } }]))
    expect(pc.asked('computer_disconnect')).toEqual([])
  })

  it('closes when somebody signs out, and when they are done with a PC that is gone', async () => {
    const pc = await own({})
    await act(async () => page.events.onmessage({ e: 'link', state: 'ended', why: 'closed' }))
    await waitFor(() => expect(pc.asked('plugin:window|close')).toHaveLength(1))
    await act(() => pc.change({ account: { state: 'out', email: null, problem: null }, devices: [] }))
    expect(pc.asked('plugin:window|close')).toHaveLength(2)
  })
})

describe('Keys for a certain PC', () => {
  const press = (key: string, keyCode: number) => fireEvent.keyDown(document.activeElement!, { key, keyCode, ctrlKey: true, altKey: true })
  const shortcuts = () => within(screen.getByRole('region', { name: 'Shortcuts' }))

  it('open it from every page, and go to its tab', async () => {
    const pc = await tabs()
    press('1', 49)
    await waitFor(() => expect(pc.asked('computer_connect')).toHaveLength(2))
    const [, second] = pc.asked('computer_connect') as Args[]
    expect(second.id).not.toBe('office')
    press('2', 50)
    await waitFor(() => expect(screen.getAllByRole('tab', { selected: true }).find(one => !one.closest('[inert]'))).toHaveAccessibleName(/^Office PC/))
    expect(pc.asked('computer_connect')).toHaveLength(2)
  })

  it('go through the window with the tabs from a window of its own', async () => {
    const pc = await own({})
    press('1', 49)
    expect(pc.asked('window_go')).toMatchObject([{ id: 'living' }])
    // Here it is already.
    press('2', 50)
    expect(pc.asked('window_go')).toHaveLength(1)
  })

  it('can be changed in the settings', async () => {
    const pc = await show()
    await pc.user.click(button('Settings'))
    await pc.user.click(screen.getByRole('button', { name: /^Shortcuts/ }))
    const row = () => shortcuts().getByRole('button', { name: /^Keys for Office PC/ })
    const before = row().textContent!
    await pc.user.click(row())
    press('PageDown', 34)
    expect(shortcuts().getByText('Ctrl+Alt+Page Down is already there for “Next open PC”.')).toBeVisible()
    press('o', 79)
    await waitFor(() => expect(row()).toHaveTextContent('Ctrl+Alt+O'))
    expect(pc.asked('choices_change')).toEqual([{ patch: { jumps: { office: 'Ctrl+Alt+O' } } }])
    expect(row()).toHaveFocus()
    // While somebody chooses, nothing opens.
    expect(pc.asked('computer_connect')).toEqual([])
    press('o', 79)
    await waitFor(() => expect(pc.asked('computer_connect')).toHaveLength(1))
    expect(before).not.toBe('Ctrl+Alt+O')
  })

  it('can be as at first again, or gone', async () => {
    const pc = await show()
    await pc.user.click(button('Settings'))
    await act(() => pc.choose({ jumps: { next: 'Ctrl+Alt+N' } }))
    await pc.user.click(screen.getByRole('button', { name: /^Shortcuts/ }))
    await pc.user.click(button('Keys for Next open PC: Ctrl+Alt+N'))
    await pc.user.click(button('As at first'))
    await pc.user.click(await screen.findByRole('button', { name: 'Keys for Next open PC: Ctrl+Alt+Page Down' }))
    await pc.user.click(button('No keys'))
    await screen.findByRole('button', { name: 'Keys for Next open PC: none' })
    expect(pc.asked('choices_change')).toEqual([{ patch: { jumps: { next: null } } }, { patch: { jumps: { next: '' } } }])
  })
})
