import { emit } from '@tauri-apps/api/event'
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { usual, type Args } from './dev/pretend'
import type { Device, Link, ToHost } from './lib/remote'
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

type There = Args & { heard: ToHost[]; gone: boolean }
let there: There[]
const displays = [{ id: 1, name: 'Screen 1', width: 1920, height: 1200, primary: true }]

beforeEach(() => { there = [] })

/** The window, and what happens on the PCs that somebody opens. */
async function begin() {
  const page = await show()
  const find = (tab: unknown) => [...there].reverse().find(one => one.tab === tab)
  Object.assign(page.answers, {
    computer_connect: (args: Args) => void there.push({ ...args, heard: [], gone: false }),
    computer_send: ({ tab, message }: Args) => void find(tab)?.heard.push(message),
    computer_disconnect({ tab }: Args) { const pc = find(tab); if (pc) pc.gone = true },
  })
  const say = (pc: There, link: Link) => act(async () => pc.events.onmessage({ e: 'link', ...link }))
  /** Opens this PC from the start page, and shows its first picture. */
  async function open(name: string) {
    if (there.length) await page.user.click(tab('Home'))
    const before = there.length
    await page.user.click(button(`Connect to ${name}`))
    await waitFor(() => expect(there).toHaveLength(before + 1))
    const pc = there[before]
    await say(pc, { state: 'connecting' })
    await say(pc, { state: 'connected' })
    await act(async () => pc.events.onmessage({ e: 'message', message: { t: 'welcome', displays, display: 1, files: true, door: true } }))
    await act(async () => pc.media.onmessage(new Uint8Array(20).fill(1).buffer))
    return pc
  }
  return { ...page, open, say }
}

/** Every PC has the list in its own bar. This is the one that can be used now. */
const list = () => within([...document.querySelectorAll<HTMLElement>('[role=tablist]')].filter(list => !list.closest('[inert]'))[0])
const tab = (name: string | RegExp) => list().getByRole('tab', { name })
const close = (name: string) => list().getByRole('button', { name: `Close ${name}` })
const tabs = () => list().getAllByRole('tab').map(one => one.ariaLabel)
const front = () => list().getByRole('tab', { selected: true }).ariaLabel
const field = (name: string) => screen.getByLabelText(new RegExp(`^Screen of ${name}`))
const pauses = (pc: There) => pc.heard.flatMap(message => (message.t === 'pause' ? [message.on] : []))
const press = (key: string, more = {}) => fireEvent.keyDown(document.activeElement!, { key, code: key, ctrlKey: true, altKey: true, ...more })

describe('Several PCs', () => {
  it('have tabs beside the start page, and changing does not connect again', async () => {
    const { user, open, asked } = await begin()
    expect(screen.queryByRole('tablist')).toBeNull()
    const office = await open('Office PC')
    expect(tabs()).toEqual(['Home', 'Office PC'])
    const living = await open('Living room')
    expect([tabs(), front()]).toEqual([['Home', 'Office PC', 'Living room'], 'Living room'])
    expect(field('Living room')).toHaveFocus()
    // The one behind stays connected, but nothing comes from it.
    await waitFor(() => expect(pauses(office)).toEqual([true]))
    await user.click(tab('Office PC'))
    expect(field('Office PC')).toHaveFocus()
    await waitFor(() => expect([pauses(office), pauses(living)]).toEqual([[true, false], [true]]))
    expect(there).toHaveLength(2)
    expect(there.some(({ gone }) => gone)).toBe(false)
    // The native half knows which one shares the clipboard, and Windows shows its name.
    await waitFor(() => expect(asked('computer_front').map(({ tab }) => tab)).toEqual([0, office.tab, 0, living.tab, office.tab]))
    expect(asked('plugin:window|set_title').at(-1)).toMatchObject({ value: 'Office PC · NodeDesk' })
    await user.click(tab('Home'))
    expect(title()).toHaveTextContent('Your devices')
    expect(title()).toHaveFocus()
    expect(asked('plugin:window|set_title').at(-1)).toMatchObject({ value: 'NodeDesk' })
  })

  it('are open only once', async () => {
    const { user, open } = await begin()
    await open('Office PC')
    await user.click(tab('Home'))
    expect(rows()[0]).toBe('Office PCOnlineShowSend files')
    await user.click(button('Show Office PC'))
    expect([tabs(), front(), there.length]).toEqual([['Home', 'Office PC'], 'Office PC', 1])
  })

  it('can be closed one by one without touching the others', async () => {
    const { user, open } = await begin()
    const [office, living] = [await open('Office PC'), await open('Living room')]
    await user.click(close('Office PC'))
    await waitFor(() => expect(office.gone).toBe(true))
    expect([tabs(), front(), living.gone]).toEqual([['Home', 'Living room'], 'Living room', false])
    expect(pauses(living)).toEqual([])
    await user.click(close('Living room'))
    expect(screen.queryByRole('tablist')).toBeNull()
    expect(title()).toHaveFocus()
    await waitFor(() => expect(living.gone).toBe(true))
  })

  it('show in their tabs when a connection breaks off, comes back, or is over', async () => {
    const { user, open, say } = await begin()
    const office = await open('Office PC')
    await open('Living room')
    await say(office, { state: 'reconnecting' })
    expect([tabs(), front()]).toEqual([['Home', 'Office PC, connecting', 'Living room'], 'Living room'])
    expect(field('Living room')).toHaveFocus()
    await say(office, { state: 'connected' })
    expect(tabs()[1]).toBe('Office PC')
    await say(office, { state: 'ended', why: 'off' })
    expect(tabs()[1]).toBe('Office PC, not connected')
    expect(field('Living room')).toHaveFocus()
    // It can begin again in the same tab.
    await user.click(tab(/^Office PC/))
    await user.click(button('Try again'))
    await waitFor(() => expect(there).toHaveLength(3))
    expect([there[2].id, there[2].tab, tabs()[1]]).toEqual(['office', office.tab, 'Office PC, connecting'])
  })

  it('can be used with the keys only', async () => {
    const { user, open } = await begin()
    const [office, living] = [await open('Office PC'), await open('Living room')]
    press('PageUp')
    expect([front(), field('Office PC')]).toEqual(['Office PC', document.activeElement])
    press('PageUp')
    expect([front(), title()]).toEqual(['Home', document.activeElement])
    press('PageDown', { repeat: true })
    expect(front()).toBe('Home')
    press('PageUp')
    expect(front()).toBe('Living room')
    // They hear nothing of these keys, only that everything is let go.
    expect([...office.heard, ...living.heard].filter(message => message.t === 'input' && message.event.k !== 'release')).toEqual([])
    // Through the list itself the focus stays there, on every page.
    press('Home')
    expect(tab('Living room')).toHaveFocus()
    await user.keyboard('{ArrowLeft}')
    expect(tab('Office PC')).toHaveFocus()
    await user.keyboard('{Home}')
    expect([front(), tab('Home')]).toEqual(['Home', document.activeElement])
    await user.keyboard('{Delete}')
    expect(tabs()).toHaveLength(3)
    await user.keyboard('{End}')
    expect(tab('Living room')).toHaveFocus()
    await user.keyboard('{Delete}')
    expect([tabs(), front()]).toEqual([['Home', 'Office PC'], 'Office PC'])
    expect(tab('Office PC')).toHaveFocus()
    await user.keyboard('{Escape}')
    expect(field('Office PC')).toHaveFocus()
    press('Home')
    await user.keyboard('{Delete}')
    expect(title()).toHaveFocus()
  })

  it('can be opened with the plus, which has only those that are there and not open yet', async () => {
    const { user, open, asked, change } = await begin()
    await open('Office PC')
    const looking = () => asked('remote_looking').map(({ yes }) => yes).at(-1)
    const menu = () => within(screen.getByRole('menu', { name: 'Open another PC' }))
    const names = () => menu().getAllByRole('menuitem').map(one => one.textContent)
    const plus = () => [...document.querySelectorAll<HTMLElement>('nav button')].find(one => one.ariaLabel === 'Open another PC' && !one.closest('[inert]'))!
    expect(looking()).toBe(false)
    await user.click(plus())
    expect(looking()).toBe(true)
    // The laptop is off, and a phone has no screen to show.
    expect(names()).toEqual(['All devices'])
    expect(menu().getByText('No other PC is online.')).toBeVisible()
    const living = (here: Device['here']) => usual.devices.map(device => (device.id === 'living' ? { ...device, here } : device))
    await act(() => change({ asking: true, devices: living(null) }))
    expect(menu().getByText('Looking for your PCs…')).toBeVisible()
    await act(() => change({ asking: false, devices: living('yes') }))
    expect(names()).toEqual(['Living room', 'All devices'])
    expect(menu().getByRole('status')).toBeEmptyDOMElement()
    await user.click(menu().getByRole('menuitem', { name: 'Living room' }))
    await waitFor(() => expect(there.map(({ id }) => id)).toEqual(['office', 'living']))
    expect([tabs().length, looking()]).toEqual([3, false])
    await user.click(plus())
    await user.click(menu().getByRole('menuitem', { name: 'All devices' }))
    expect(front()).toBe('Home')
  })

  it('get the keyboard back from a line that goes away only when they are in front', async () => {
    const { user, open } = await begin()
    await open('Office PC')
    const living = await open('Living room')
    await act(async () => living.events.onmessage({ e: 'files', job: 'send', state: 'failed', why: 'failed', name: 'a.txt', nth: 1, count: 1, bytes: 0, size: 9 }))
    const cross = [...document.querySelectorAll<HTMLElement>('main button')].find(one => one.ariaLabel === 'Dismiss' && !one.closest('[inert]'))
    act(() => cross!.focus())
    await user.keyboard('{Enter}')
    expect(field('Living room')).toHaveFocus()
  })

  it('get files only when they are in front', async () => {
    const { user, open, asked } = await begin()
    await open('Office PC')
    await open('Living room')
    const drop = () => act(async () => {
      const position = { x: 1, y: 1 }
      await emit('tauri://drag-enter', { paths: ['C:\\a.txt'], position })
      await emit('tauri://drag-drop', { paths: ['C:\\a.txt'], position })
    })
    await drop()
    await waitFor(() => expect(asked('files_send').map(({ to }) => to)).toEqual(['living']))
    await user.click(tab('Office PC'))
    await drop()
    await waitFor(() => expect(asked('files_send').map(({ to }) => to)).toEqual(['living', 'office']))
  })

  it('have the names that they have now, and are gone after signing out', async () => {
    const { open, change } = await begin()
    const office = await open('Office PC')
    await act(() => change({ devices: usual.devices.map(device => (device.id === 'office' ? { ...device, name: 'Studio' } : device)) }))
    expect(tabs()).toEqual(['Home', 'Studio'])
    expect(there).toHaveLength(1)
    await act(() => change({ account: { state: 'out', email: null, problem: null }, devices: [] }))
    expect(screen.queryByRole('tablist')).toBeNull()
    await waitFor(() => expect(office.gone).toBe(true))
  })

  it('leave the settings as they are', async () => {
    const { user, open } = await begin()
    await open('Office PC')
    await user.click(tab('Home'))
    await user.click(button('Settings'))
    await user.click(tab('Office PC'))
    await user.click(tab('Home'))
    expect(title()).toHaveTextContent('Settings')
    expect(within(screen.getByRole('navigation', { name: 'Tabs' })).getAllByRole('tab')).toHaveLength(2)
  })
})
