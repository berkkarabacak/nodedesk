import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent, { type UserEvent } from '@testing-library/user-event'
import { emit } from '@tauri-apps/api/event'
import { useRef, useState } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TabList } from '../components/TabList'
import { job, past, pretend, usual, type Args } from '../dev/pretend'
import { useFullScreen } from '../lib/fullscreen'
import type { Board, Choices, Files, HelperLine, HelperState, Link, ScreenState, ToHost, ToViewer, Why } from '../lib/remote'
import type { Turn } from '../lib/tabs'
import { road } from '../lib/words'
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

/** The microphone here. The browser of the tests has none. */
const ears = vi.hoisted(() => ({ open: [] as { id: string; words: ((piece: Int16Array) => void) | null; lost: () => void; close(): void }[], attempts: 0, problem: '' }))
vi.mock('../lib/microphone', async original => ({
  ...await original<typeof import('../lib/microphone')>(),
  Microphone: {
    async open(id: string, lost: () => void) {
      ears.attempts++
      if (ears.problem) throw new DOMException('', ears.problem)
      const one = { id, lost, words: null, level: () => 70, close() { ears.open = ears.open.filter(other => other !== one) } }
      ears.open = [...ears.open, one]
      return one
    },
  },
}))

const displays = [
  { id: 1, name: 'Screen 1', width: 1920, height: 1200, primary: true },
  { id: 2, name: 'Screen 2', width: 1920, height: 1080, primary: false },
]
const turn = vi.fn<(turn: Turn) => void>()
/** Its tab is closed. */
const left = () => turn.mock.calls.some(([{ t }]) => t === 'close')
let connections: Args[]
let sent: ToHost[]
let native: ReturnType<typeof pretend>

const usualChoices: Choices = {
  folder: null, tell: true, lidRead: false, hearRead: false, quality: 'auto', sound: true, keys: true, touchpad: false, clipboard: true, menu: true, windows: false, jumps: {}, pcs: {}, together: true, mine: [],
}

const office = { id: 'office', name: 'Office' }

/** What App.tsx does around it. */
function Window({ showing, kept, pc = office }: { showing: boolean; kept: Choices | null | undefined; pc?: { id: string; name: string } }) {
  const page = useRef<HTMLDivElement>(null)
  const screen = useFullScreen(page, true, kept?.keys !== false)
  const [barOpen, setBarOpen] = useState(false)
  return (
    <div ref={page}>
      <Viewer
        tab={1} pc={pc} front handed={false} out={null} showing={showing} several={false} kept={kept} screen={screen} barOpen={barOpen} onBar={setBarOpen} turn={turn}
        tabs={<TabList tabs={{ open: [{ tab: 1, pc, going: 'on' }], front: 1, last: 1 }} turn={turn} others={{ devices: [], connected: [], asking: false, offline: false }} />}
      />
    </div>
  )
}

/** `unknown`: nobody has said yet what was chosen on this PC. */
function show(kept: Partial<Choices> | null | 'unknown' = {}, pc = office) {
  const page = (showing: boolean, kept: Partial<Choices> | null | 'unknown') => (
    <Window showing={showing} kept={kept === 'unknown' ? undefined : kept && { ...usualChoices, ...kept }} pc={pc} />
  )
  const view = render(page(true, kept))
  return {
    ...view, user: userEvent.setup(),
    showing: (now: boolean) => view.rerender(page(now, kept)), choose: (kept: Partial<Choices>) => view.rerender(page(true, kept)),
  }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const noButton = (name: string | RegExp) => expect(screen.queryByRole('button', { name })).toBeNull()
const asked = (command: string) => native.calls.filter(([name]) => name === command).map(([, args]) => args)
/** The lines over the lower part of the picture. */
const lines = () => screen.queryAllByRole('listitem').map(line => line.textContent)
const last = () => connections[connections.length - 1]
const link = (state: Link) => act(async () => last().events.onmessage({ e: 'link', ...state }))
const message = (message: ToViewer) => act(async () => last().events.onmessage({ e: 'message', message }))
const picture = () => act(async () => last().media.onmessage(new Uint8Array(20).fill(1).buffer))
const field = () => screen.getByLabelText(/^Screen of Office/)
/** The sentence that covers the picture. Before it are how quick the connection is and how files are. */
const card = () => screen.getAllByRole('status')[2]
/** Chooses from a list in the bar. */
async function choose(user: UserEvent, list: string, name: string) {
  await user.click(button(new RegExp(`^${list}:`)))
  await user.click(screen.getByRole('menuitemradio', { name }))
}
/** It is behind the three dots. */
async function openHelper(user: UserEvent) {
  await user.click(button('More'))
  await user.click(button('AI helper'))
}
/** What the other PC heard, but not what pointer and keyboard did. */
const orders = () => sent.filter(message => message.t !== 'input')

/** Connects and shows the first picture. */
async function connect() {
  await waitFor(() => expect(connections).toHaveLength(1))
  await link({ state: 'connecting' })
  await link({ state: 'connected' })
  await message({ t: 'welcome', displays, display: 1 })
  await picture()
}

beforeEach(() => {
  turn.mockClear()
  localStorage.clear()
  Object.assign(ears, { open: [], attempts: 0, problem: '' })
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
    noButton(/^Picture/)
    // Somebody was still typing.
    await user.keyboard('ab {Enter}')
    expect(card()).toHaveTextContent('Office does not answer.')
    await user.tab()
    await user.tab()
    expect(screen.getByRole('button', { name: 'Try again' })).toHaveFocus()
    await user.keyboard('{Enter}')
    await waitFor(() => expect(connections).toHaveLength(2))
    expect(card()).toHaveTextContent('Connecting to Office…')
    expect(left()).toBe(false)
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
    await user.click(screen.getByRole('button', { name: 'Close' }))
    expect(left()).toBe(true)
  })

  it('does not close the list of other PCs when the picture comes, and gets the keyboard after it', async () => {
    const { user } = show()
    await waitFor(() => expect(connections).toHaveLength(1))
    await user.click(button('Open another PC'))
    await connect()
    expect(screen.getByRole('menu', { name: 'Open another PC' })).toBeVisible()
    fireEvent.pointerDown(document.body)
    await waitFor(() => expect(field()).toHaveFocus())
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('is left without a word when the person wanted that', async () => {
    show()
    await connect()
    await link({ state: 'ended', why: 'closed' as Why })
    expect(left()).toBe(true)
  })

  it('does as the controls say, and the keyboard stays with it', async () => {
    const { user } = show()
    await connect()
    await choose(user, 'Screen', 'Screen 2')
    expect(field()).toHaveFocus()
    await user.click(button('Sound'))
    await user.click(screen.getByRole('switch', { name: 'Hear Office here' }))
    await user.click(screen.getByRole('switch', { name: 'Hear Office here' }))
    await user.keyboard('{Escape}')
    expect(field()).toHaveFocus()
    await waitFor(() => expect(orders()).toEqual([
      { t: 'display', id: 2 }, { t: 'sound', on: false }, { t: 'sound', on: true },
    ]))
    // The PC decides which screen it shows.
    expect(button('Screen: Screen 1')).toBeVisible()
    await message({ t: 'displays', displays, display: 2 })
    expect(button('Screen: Screen 2')).toBeVisible()
    await user.click(button('Close Office'))
    expect(left()).toBe(true)
  })

  it('has lists that say what counts now and close without a choice', async () => {
    const { user } = show()
    await connect()
    await user.click(button('Screen: Screen 1'))
    expect(screen.getAllByRole('menuitemradio').map(one => [one.textContent, one.ariaChecked])).toEqual([['Screen 1', 'true'], ['Screen 2', 'false']])
    expect(screen.getByRole('menuitemradio', { name: 'Screen 1' })).toHaveFocus()
    await user.keyboard('{Escape}')
    expect(screen.queryByRole('menu')).toBeNull()
    expect(field()).toHaveFocus()
    // Whoever has no mouse stays in the bar, and walks through the list with the arrows.
    act(() => button('Screen: Screen 1').focus())
    await user.keyboard('{Enter}{ArrowDown}{Enter}')
    expect(button('Screen: Screen 1')).toHaveFocus()
    await user.keyboard('{Escape}')
    expect(field()).toHaveFocus()
    await waitFor(() => expect(orders()).toEqual([{ t: 'display', id: 2 }]))
  })

  it('does not get the keyboard back while a sentence covers it', async () => {
    const { user } = show()
    await connect()
    await message({ t: 'screen', state: 'off' })
    // Another screen may show something.
    await choose(user, 'Screen', 'Screen 2')
    expect(field()).not.toHaveFocus()
    fireEvent.keyDown(button('Close Office'), { key: 'Escape', code: 'Escape', keyCode: 27 })
    expect(field()).not.toHaveFocus()
    await message({ t: 'screen', state: 'shown' })
    expect(field()).toHaveFocus()
  })

  it('closes a list when the connection breaks, and gets no keys then', async () => {
    const { user } = show()
    await connect()
    await user.click(button(/^Screen/))
    await link({ state: 'reconnecting' })
    expect(screen.queryByRole('menu')).toBeNull()
    expect(field()).not.toHaveFocus()
    await link({ state: 'connected' })
    expect(field()).toHaveFocus()
  })

  it('has no list of screens if it has only one', async () => {
    show()
    await connect()
    await message({ t: 'displays', displays: displays.slice(0, 1), display: 1 })
    noButton(/^Screen/)
  })

  it('has only the ways out while there is no picture', async () => {
    show()
    const bar = () => within(screen.getByRole('navigation', { name: 'Controls' }))
    const names = () => bar().getAllByRole('button').map(one => one.ariaLabel || one.textContent)
    await waitFor(() => expect(connections).toHaveLength(1))
    expect(names()).toEqual(['Close Office', 'Open another PC', 'Full screen'])
    await connect()
    expect(names()).toEqual(['Close Office', 'Open another PC', 'Screen: Screen 1', 'Sound', 'Clipboard', 'Full screen', 'More'])
    for (const state of [{ state: 'reconnecting' }, { state: 'ended', why: 'off' }] as const) {
      await link(state)
      expect(names()).toEqual(['Close Office', 'Open another PC', 'Full screen'])
      expect(bar().getByText('Office')).toBeVisible()
    }
  })

  describe('has in "More"', () => {
    const more = () => within(screen.getByRole('dialog', { name: 'More' }))
    const keys = () => sent.flatMap(message => (message.t === 'input' && message.event.k === 'key' ? [[message.event.vk, message.event.down]] : []))

    it('only what has no place in the bar', async () => {
      const { user } = show()
      await connect()
      await user.click(button('More'))
      expect(more().getAllByRole('radio').map(one => one.textContent)).toEqual(['Whole picture', 'Original', '150 %', '200 %'])
      expect(more().queryByRole('switch')).toBeNull()
    })

    it('a switch for the loudspeakers there, if that PC can do that, and it is kept', async () => {
      const { user } = show({ pcs: { office: { quality: 'auto', sound: true, silent: true } } })
      await connect()
      await waitFor(() => expect(orders()).toEqual([{ t: 'quiet', on: true }]))
      await user.click(button('Sound'))
      const panel = () => within(screen.getByRole('dialog', { name: 'Sound' }))
      expect(panel().queryByRole('switch', { name: 'Silent there' })).toBeNull()
      await message({ t: 'welcome', displays, display: 1, quiet: true })
      expect(panel().getByText('The loudspeakers of Office are off while you are connected.')).toBeVisible()
      await user.click(panel().getByRole('switch', { name: 'Silent there', checked: true }))
      await waitFor(() => expect(orders()).toEqual([{ t: 'quiet', on: true }, { t: 'quiet', on: false }]))
      expect(asked('choices_change')).toEqual([{ patch: { pcs: { office: { quality: 'auto', sound: true, silent: false } } } }])
    })

    it('a switch for a black screen there, which goes back when somebody presses a key at that PC', async () => {
      const { user } = show()
      await connect()
      const flip = () => more().getByRole('switch', { name: 'Black screen there' })
      await user.click(button('More'))
      expect(more().queryByRole('switch')).toBeNull()
      await message({ t: 'welcome', displays, display: 1, dark: true })
      await user.click(flip())
      expect(orders()).toEqual([{ t: 'dark', on: true }])
      expect(flip()).toBeChecked()
      await message({ t: 'dark', on: false })
      expect(flip()).not.toBeChecked()
      expect(screen.getByText('Office cannot make its screen black right now.')).toBeVisible()
      await user.click(flip())
      await message({ t: 'dark', on: true })
      expect(flip()).toBeChecked()
      await message({ t: 'dark', on: false })
      expect(flip()).not.toBeChecked()
      expect(screen.getByText(/^The screen of Office can be seen there again\. Somebody pressed a key/)).toBeVisible()
      await user.click(flip())
      await user.click(flip())
      expect(orders().at(-1)).toEqual({ t: 'dark', on: false })
      expect(asked('choices_change')).toEqual([])
    })

    it('keys that Windows here would take for itself', async () => {
      const { user } = show()
      await connect()
      await user.click(button('More'))
      await user.click(more().getByRole('button', { name: 'Last window' }))
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(field()).toHaveFocus()
      await waitFor(() => expect(keys()).toEqual([[0x12, true], [0x09, true], [0x09, false], [0x12, false]]))
    })

    it('shortcuts that the person has made on a phone', async () => {
      const { user } = show({ mine: [{ name: 'Dictate', keys: [17, 124] }] })
      await connect()
      await user.click(button('More'))
      await user.click(more().getByRole('button', { name: 'Dictate' }))
      await waitFor(() => expect(keys()).toEqual([[17, true], [124, true], [124, false], [17, false]]))
    })

    it('the size of the picture, and the other PC sends as many pixels as are shown', async () => {
      const { user } = show()
      await connect()
      const frame = document.querySelector('canvas')!.parentElement!
      const whole = frame.style.width
      await user.click(button('More'))
      await user.click(more().getByRole('radio', { name: '150 %' }))
      expect(frame.style.width).toBe('2880px')
      await waitFor(() => expect(orders()).toContainEqual({ t: 'size', width: 2880, height: 1800 }))
      await user.click(more().getByRole('radio', { name: 'Whole picture' }))
      expect(frame.style.width).toBe(whole)
    })

    it('a button that saves what is seen, and says where', async () => {
      const png = new Blob([new Uint8Array([1, 2, 3])])
      vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation(done => done(png))
      const { user } = show({ folder: 'Films' })
      await connect()
      await user.click(button('More'))
      await user.click(more().getByRole('button', { name: 'Save a picture' }))
      expect(await screen.findByText('Office 2026-12-29 03.10.00.png is in your Films folder.')).toBeVisible()
      expect(asked('computer_picture')).toHaveLength(1)
      expect(field()).toHaveFocus()
    })
  })

  it('says that the connection is slow, and not after one slow moment', async () => {
    show()
    await connect()
    const measured = (...times: number[]) => act(async () => times.forEach(ms => last().events.onmessage({ e: 'stats', fps: 30, ms, direct: true, kbps: 1 })))
    await measured(20, 30, 25, 900)
    expect(screen.queryByText(/low connection/)).toBeNull()
    await measured(200, 250, 220)
    expect(screen.getByText('Slow connection')).toBeVisible()
    await measured(700, 700, 700)
    expect(screen.getByText('Very slow connection')).toBeVisible()
    await link({ state: 'reconnecting' })
    await link({ state: 'connected' })
    expect(screen.queryByText(/low connection/)).toBeNull()
  })

  it('says how what is sent gets to the other PC, and why it takes the long way', async () => {
    show()
    await connect()
    const goes = (way: object) => act(async () => last().events.onmessage({ e: 'stats', fps: 30, ms: 200, kbps: 1, direct: false, ...way }))
    const says = () => {
      fireEvent.click(screen.getByRole('button', { name: 'More' }))
      const sentence = document.querySelector('[data-road]')?.textContent ?? null
      fireEvent.click(screen.getByRole('button', { name: 'More' }))
      return sentence
    }
    // Nobody wonders about the first seconds.
    await goes({})
    expect(says()).toBeNull()
    for (const way of ['other', 'vpnThere'] as const) {
      await goes({ detour: way })
      expect(says()).toBe(road(way, 'Office'))
    }
    expect(screen.getByText('Slow connection').closest('p')).toHaveAttribute('title', `Slow connection. ${road('vpnThere', 'Office')}`)
    await goes({ direct: true })
    expect(says()).toBe(road('direct', 'Office'))
    await link({ state: 'reconnecting' })
    await link({ state: 'connected' })
    expect(says()).toBeNull()
  })

  describe('in a narrow window', () => {
    const narrow = () => ({ matches: false, addEventListener() {}, removeEventListener() {} })
    beforeEach(() => { Object.defineProperty(window, 'matchMedia', { configurable: true, value: narrow }) })
    afterEach(() => { Reflect.deleteProperty(window, 'matchMedia') })
    const more = () => within(screen.getByRole('dialog', { name: 'More' }))

    it('has the rest of the controls in "More"', async () => {
      const { user } = show()
      await connect()
      await message({ t: 'welcome', displays, display: 1, files: true })
      await message({ t: 'helper', state: 'ready' })
      expect(within(screen.getByRole('navigation')).getAllByRole('button').map(one => one.ariaLabel ?? one.textContent)).toEqual([
        'Close Office', 'Open another PC', 'Send files', 'Full screen', 'More',
      ])
      await user.click(button('More'))
      expect(more().getByRole('radio', { name: 'Screen 1' })).toHaveFocus()
      await user.click(more().getByRole('radio', { name: 'Screen 2' }))
      expect(more().queryByRole('button', { name: 'Get files' })).toBeNull()
      await user.click(more().getByRole('button', { name: 'Sound' }))
      const hear = within(screen.getByRole('dialog', { name: 'Sound' })).getByRole('switch', { name: 'Hear Office here' })
      expect(hear).toHaveFocus()
      await user.click(hear)
      await waitFor(() => expect(orders()).toEqual([{ t: 'display', id: 2 }, { t: 'sound', on: false }]))
      expect(hear).not.toBeChecked()
      await user.keyboard('{Escape}')
      expect(screen.queryByRole('dialog')).toBeNull()
      await user.click(button('More'))
      expect(more().getByRole('button', { name: 'Sound off' })).toBeVisible()
      await user.click(more().getByRole('button', { name: 'Clipboard' }))
      expect(within(screen.getByRole('dialog', { name: 'Clipboard' })).getByRole('switch', { name: 'Share the clipboard' })).toHaveFocus()
      await user.keyboard('{Escape}')
      await user.click(button('More'))
      await user.click(more().getByRole('button', { name: 'AI helper' }))
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(screen.getByRole('textbox', { name: 'What the helper should do' })).toHaveFocus()
    })

    it('can do that without a mouse', async () => {
      const { user } = show()
      await connect()
      await message({ t: 'displays', displays: displays.slice(0, 1), display: 1 })
      fireEvent.keyDown(field(), { key: 'Home', code: 'Home', keyCode: 36, ctrlKey: true, altKey: true })
      await user.tab()
      await user.tab()
      await user.tab()
      expect(button('More')).toHaveFocus()
      await user.keyboard('{Enter}{ArrowRight}{Tab>8/}{Enter} {Escape}')
      expect(button('More')).toHaveFocus()
      await waitFor(() => expect(orders()).toEqual([{ t: 'size', width: 1920, height: 1200 }, { t: 'sound', on: false }]))
      await user.keyboard('{Escape}')
      expect(field()).toHaveFocus()
    })
  })

  describe('under "Sound"', () => {
    const there: ToViewer = { t: 'welcome', displays, display: 1, check: true, microphone: true }
    const devices: ToViewer = {
      t: 'devices', speakers: [{ id: 'a', name: 'Box', used: true }, { id: 'b', name: 'Headphones', used: false }],
      microphones: [{ id: 'c', name: 'Webcam', used: true }, { id: 'd', name: 'Headset', used: false }],
    }
    const panel = () => within(screen.getByRole('dialog', { name: 'Sound' }))
    const bar = (name: string) => Number(panel().getByRole('meter', { name: `${name}: level` }).ariaValueNow)
    const talk = () => panel().getByRole('switch', { name: 'Use my microphone on Office' })
    const spoke = () => asked('computer_speak').map(({ rate }) => rate)

    it('shows which devices both PCs use and how loud they are, as long as somebody looks', async () => {
      const { user } = show()
      await connect()
      await message(there)
      expect(orders()).toEqual([])
      await waitFor(() => expect(ears.open).toHaveLength(1))
      await user.click(button('Sound, microphone on'))
      await waitFor(() => expect(orders()).toEqual([{ t: 'check', on: true }]))
      await message(devices)
      await message({ t: 'levels', speaker: 30, microphone: 50 })
      expect(panel().getByLabelText('Speakers on Office')).toHaveDisplayValue('Box')
      expect(panel().getByLabelText('Microphone on Office')).toHaveDisplayValue('Webcam')
      await waitFor(() => expect([bar('Speakers on Office'), bar('Microphone on Office'), bar('Microphone here')]).toEqual([30, 50, 70]))
      await user.click(talk())
      await user.selectOptions(panel().getByLabelText('Speakers on Office'), 'Headphones')
      await user.selectOptions(panel().getByLabelText('Microphone on Office'), 'Headset')
      await user.click(panel().getByRole('button', { name: 'Play a test sound' }))
      // The other PC decides what counts.
      expect(panel().getByLabelText('Speakers on Office')).toHaveDisplayValue('Box')
      await user.keyboard('{Escape}')
      await waitFor(() => expect(orders()).toEqual([
        { t: 'check', on: true }, { t: 'choose', kind: 'speaker', id: 'b' }, { t: 'choose', kind: 'microphone', id: 'd' }, { t: 'chime' }, { t: 'check', on: false },
      ]))
      expect(ears.open).toHaveLength(0)
      expect(spoke()).toEqual([16000, null])
    })

    it('gives the other PC a virtual microphone', async () => {
      const { user } = show()
      await connect()
      await message({ ...there, microphone: false, cable: true })
      await user.click(button('Sound'))
      expect(talk()).toBeDisabled()
      const status = () => panel().getByRole('status')
      expect(status()).toHaveTextContent(/NodeDesk can set that up now/)
      await user.click(panel().getByRole('button', { name: 'Set up the microphone' }))
      expect(status()).toHaveTextContent(/somebody there has to choose Yes/)
      await waitFor(() => expect(orders()).toContainEqual({ t: 'cable' }))
      await message({ t: 'cable', state: 'refused' })
      expect(status()).toHaveTextContent(/nothing has changed/)
      expect(panel().getByRole('button', { name: 'Set up the microphone' })).toBeEnabled()
      await message({ t: 'cable', state: 'restart' })
      expect(panel().queryByRole('button', { name: 'Set up the microphone' })).toBeNull()
      await message({ t: 'cable', state: 'ready' })
      expect(talk()).toBeEnabled()
    })

    it('lets the programs there hear the microphone here from the start, until somebody turns it off', async () => {
      const { user, showing } = show()
      await connect()
      expect(ears.open).toHaveLength(0)
      await message(there)
      await waitFor(() => expect(spoke()).toEqual([16000]))
      await user.click(button('Sound, microphone on'))
      expect(talk()).toBeChecked()
      await message(devices)
      expect(panel().getByLabelText('Microphone on Office')).toBeDisabled()
      act(() => ears.open[0].words?.(Int16Array.from([1, -2])))
      await waitFor(() => expect(native.calls.filter(([name]) => name === 'computer_words').map(([, words]) => words)).toEqual([Uint8Array.from([1, 0, 254, 255])]))
      // It goes on when nobody looks at the levels any more, but not when nobody sees the PC.
      await user.keyboard('{Escape}')
      expect(ears.open).toHaveLength(1)
      showing(false)
      await waitFor(() => expect(spoke()).toEqual([16000, null]))
      expect(ears.open).toHaveLength(0)
      showing(true)
      await waitFor(() => expect(spoke()).toEqual([16000, null, 16000]))
      // The same after a break of the connection.
      await link({ state: 'reconnecting' })
      expect(ears.open).toHaveLength(0)
      await link({ state: 'connected' })
      await waitFor(() => expect(spoke()).toHaveLength(5))
      noButton('Sound')
      await user.click(button('Sound, microphone on'))
      await user.click(talk())
      expect(button('Sound')).toBeVisible()
      await user.keyboard('{Escape}')
      await waitFor(() => expect(spoke().at(-1)).toBeNull())
      expect(ears.open).toHaveLength(0)
    })

    it('keeps one PC off when it is opened again, without touching another PC', async () => {
      const first = show()
      await connect()
      await message(there)
      await waitFor(() => expect(spoke()).toEqual([16000]))
      await first.user.click(button('Sound, microphone on'))
      await first.user.click(talk())
      expect(localStorage.getItem('microphoneOff.office')).toBe('off')
      first.unmount()
      connections = []
      sent = []

      const studio = show({}, { id: 'studio', name: 'Studio' })
      await connect()
      await message(there)
      await waitFor(() => expect(button('Sound, microphone on')).toBeVisible())
      expect(ears.open).toHaveLength(1)
      studio.unmount()
      connections = []
      sent = []

      const reopened = show()
      await connect()
      await message(there)
      expect(button('Sound')).toBeVisible()
      expect(ears.open).toHaveLength(0)
      const before = spoke().length
      await reopened.user.click(button('Sound'))
      expect(talk()).not.toBeChecked()
      await reopened.user.click(talk())
      await waitFor(() => expect(spoke()).toHaveLength(before + 1))
      expect(localStorage.getItem('microphoneOff.office')).toBeNull()
      reopened.unmount()
      connections = []
      sent = []

      show()
      await connect()
      await message(there)
      await waitFor(() => expect(button('Sound, microphone on')).toBeVisible())
    })

    it('starts nothing by itself when the automatic choice is off', async () => {
      localStorage.setItem('microphoneDefault', 'off')
      show()
      await connect()
      await message(there)
      expect(button('Sound')).toBeVisible()
      expect(ears.attempts).toBe(0)
      expect(spoke()).toEqual([])
    })

    it('opens no microphone for a PC that cannot hear it', async () => {
      show()
      await connect()
      expect(button('Sound')).toBeVisible()
      expect(ears.attempts).toBe(0)
      expect(spoke()).toEqual([])
    })

    it('does not keep it off when the other PC ends it', async () => {
      const first = show()
      await connect()
      await message(there)
      await waitFor(() => expect(spoke()).toEqual([16000]))
      await first.user.click(button('Sound, microphone on'))
      expect(talk()).toBeChecked()
      await message({ t: 'microphone', on: true })
      expect(talk()).toBeChecked()
      await message({ t: 'microphone', on: false })
      expect(talk()).not.toBeChecked()
      expect(screen.getByText('Office does not hear your microphone any more. Turn it on again under Sound.')).toBeVisible()
      expect(localStorage.getItem('microphoneOff.office')).toBeNull()
      first.unmount()
      connections = []
      sent = []

      show()
      await connect()
      await message(there)
      await waitFor(() => expect(button('Sound, microphone on')).toBeVisible())
    })

    it('says nothing about a missing microphone until somebody opens the panel', async () => {
      ears.problem = 'NotFoundError'
      const { user } = show()
      await connect()
      await message(there)
      await waitFor(() => expect(ears.attempts).toBe(1))
      expect(screen.queryByRole('alert')).toBeNull()
      expect(spoke()).toEqual([])
      await user.click(button('Sound, microphone on'))
      expect(await panel().findByRole('alert')).toHaveTextContent('This PC has no microphone. Plug one in, and it is used at once.')
    })

    it('says why something is missing when somebody looks at the levels', async () => {
      ears.problem = 'NotAllowedError'
      const { user } = show()
      await connect()
      await user.click(button('Sound'))
      expect(panel().getByText('NodeDesk on Office is older. Update it there to see and choose its devices.')).toBeVisible()
      expect(talk()).toBeDisabled()
      expect(await panel().findByRole('alert')).toHaveTextContent('Windows does not let NodeDesk use the microphone.')
      expect(orders()).toEqual([])
    })

    it('keeps what was chosen here', async () => {
      const list = [['default', 'Default - Box'], ['x', 'Box'], ['y', 'Headset']].map(([deviceId, label]) => ({ kind: 'audioinput', deviceId, label }))
      Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: { enumerateDevices: async () => list, addEventListener() {}, removeEventListener() {} } })
      try {
        const { user } = show()
        await connect()
        await user.click(button('Sound'))
        const here = () => panel().getByLabelText('Microphone here')
        await waitFor(() => expect([...here().querySelectorAll('option')].map(one => one.textContent)).toEqual(['As in Windows: Box', 'Box', 'Headset']))
        await user.selectOptions(here(), 'Headset')
        await waitFor(() => expect(ears.open.map(({ id }) => id)).toEqual(['y']))
        expect(localStorage.getItem('microphone')).toBe('y')
      } finally {
        Reflect.deleteProperty(navigator, 'mediaDevices')
      }
    })
  })

  describe('under "Clipboard"', () => {
    const panel = () => within(screen.getByRole('dialog', { name: 'Clipboard' }))
    const event = () => act(async () => last().events.onmessage({ e: 'board' }))

    it('shows what can be pasted now, and only asks for it when somebody looks', async () => {
      let board: Board | null = null
      native.answers.computer_board = () => board
      const { user } = show()
      await connect()
      await event()
      expect(asked('computer_board')).toEqual([])
      await user.click(button('Clipboard'))
      expect(await panel().findByText('Copy something on one of the two PCs')).toBeVisible()
      const at = Date.now() / 1000 - 130
      board = { here: false, at, kind: 'text', text: 'Hello', letters: 1234 }
      await event()
      expect(await panel().findByText('Hello…')).toBeVisible()
      expect(panel().getByText('Copied on Office')).toBeVisible()
      expect(panel().getByText('Text · 1,234 characters · 2 minutes ago')).toBeVisible()
      const file = { size: 1000, folder: false, png: null }
      board = { here: true, at, kind: 'files', files: [{ ...file, name: 'a.txt' }, { ...file, name: 'b.png', png: 'BBBB' }], count: 5 }
      await event()
      expect(await panel().findByText('Copied on this PC')).toBeVisible()
      expect(panel().getAllByRole('listitem').map(one => one.textContent)).toEqual(['a.txt1 KB', 'b.png1 KB', 'and 3 more'])
      expect(panel().getByText('5 files · 2 minutes ago')).toBeVisible()
      expect(panel().getAllByRole('listitem')[1].querySelector('img')).toHaveAttribute('src', 'data:image/png;base64,BBBB')
      board = { here: true, at, kind: 'picture', png: 'AAAA', width: 1920, height: 1080 }
      await event()
      expect(await panel().findByRole('img')).toHaveAttribute('src', 'data:image/png;base64,AAAA')
      expect(panel().getByText('Picture · 1920 × 1080 · 2 minutes ago')).toBeVisible()
      board = { here: true, at, kind: 'kept' }
      await event()
      expect(await panel().findByText(/^What you copied last stays on this PC/)).toBeVisible()
    })

    it('can be turned off, and says so if the other PC does not share', async () => {
      const { user, choose } = show()
      await connect()
      await user.click(button('Clipboard'))
      const shared = () => panel().getByRole('switch', { name: 'Share the clipboard' })
      await user.click(shared())
      expect(asked('choices_change')).toEqual([{ patch: { clipboard: false } }])
      choose({ clipboard: false })
      expect(shared()).not.toBeChecked()
      expect(panel().queryByText(/^Copy something/)).toBeNull()
      await message({ t: 'share', on: false })
      expect(panel().getByText(/^Office does not share its clipboard/)).toBeVisible()
    })
  })

  describe('and what somebody chose for it', () => {
    it('is there from the first moment on, and other PCs have their own', async () => {
      const { unmount } = show({ quality: 'saver', pcs: { office: { quality: 'sharp', sound: false }, studio: { quality: 'sharp', sound: true } } })
      await connect()
      expect(last().sound).toBe(false)
      expect(orders()).toEqual([{ t: 'quality', level: 'saver' }])
      expect(button('Sound off')).toBeVisible()
      unmount()
      connections = []
      sent = []
      // Without a choice for this one, the choice for all counts.
      show({ quality: 'sharp', sound: false, pcs: { studio: { quality: 'saver', sound: true } } })
      await connect()
      expect(last().sound).toBe(false)
      expect(orders()).toEqual([{ t: 'quality', level: 'sharp' }])
    })

    it('is only the sound, because the settings decide about the picture, also while it is open', async () => {
      const { choose } = show({ pcs: { office: { quality: 'sharp', sound: true } } })
      await connect()
      noButton(/^Picture/)
      expect(orders()).toEqual([])
      choose({ quality: 'saver', pcs: { office: { quality: 'sharp', sound: true } } })
      await waitFor(() => expect(orders()).toEqual([{ t: 'quality', level: 'saver' }]))
    })

    it('is kept for the next time, and for trying again', async () => {
      const { user } = show({ quality: 'sharp' })
      await connect()
      await user.click(button('Sound'))
      await user.click(screen.getByRole('switch', { name: 'Hear Office here' }))
      expect(asked('choices_change')).toEqual([{ patch: { pcs: { office: { quality: 'sharp', sound: false } } } }])
      await link({ state: 'ended', why: 'unreachable' })
      sent = []
      await user.click(button('Try again'))
      await waitFor(() => expect(connections).toHaveLength(2))
      expect(last().sound).toBe(false)
      await waitFor(() => expect(orders()).toEqual([{ t: 'quality', level: 'sharp' }]))
    })

    it('counts now also if it cannot be kept, and the window says so', async () => {
      native.answers.choices_change = () => { throw 'NodeDesk could not save this.' }
      const { user } = show()
      await connect()
      await user.click(button('Sound'))
      await user.click(screen.getByRole('switch', { name: 'Hear Office here' }))
      expect(await screen.findByText('NodeDesk could not save this.')).toBeVisible()
      expect(button('Sound off')).toBeVisible()
      await waitFor(() => expect(orders()).toEqual([{ t: 'sound', on: false }]))
    })

    it('is waited for, but only for a moment', async () => {
      vi.useFakeTimers()
      const { choose } = show('unknown')
      await act(() => vi.advanceTimersByTimeAsync(100))
      expect(connections).toHaveLength(0)
      expect(card()).toHaveTextContent('Connecting to Office…')
      await act(() => vi.advanceTimersByTimeAsync(200))
      expect(connections).toHaveLength(1)
      expect(last().sound).toBe(true)
      // It comes after all, and the same connection goes on.
      choose({ sound: false })
      await act(() => vi.advanceTimersByTimeAsync(0))
      expect(connections).toHaveLength(1)
      expect(orders()).toEqual([{ t: 'sound', on: false }])
    })

    it('does not keep it waiting when it is known', async () => {
      vi.useFakeTimers()
      show(null)
      await act(() => vi.advanceTimersByTimeAsync(0))
      expect(connections).toHaveLength(1)
    })
  })

  describe('and fingers', () => {
    const touch = (name: string, x: number) =>
      fireEvent(field(), new PointerEvent(name, { pointerType: 'touch', pointerId: 1, isPrimary: true, clientX: x, clientY: 5, bubbles: true }))
    const events = () => sent.flatMap(message => (message.t === 'input' && message.event.k !== 'release' ? [message.event.k] : []))

    it('press what is below them', async () => {
      show()
      await connect()
      touch('pointerdown', 5)
      touch('pointerup', 5)
      await waitFor(() => expect(events()).toEqual(['move', 'button', 'button']))
    })

    it('move the pointer if somebody wants that, also from now on', async () => {
      const { choose } = show()
      await connect()
      choose({ touchpad: true })
      touch('pointerdown', 5)
      touch('pointermove', 50)
      touch('pointermove', 90)
      touch('pointerup', 90)
      await waitFor(() => expect(events()).toEqual(['move']))
      expect(connections).toHaveLength(1)
    })

    it('leave nothing down when a sentence comes over the picture', async () => {
      show()
      await connect()
      touch('pointerdown', 5)
      touch('pointermove', 50)
      await message({ t: 'screen', state: 'locked' })
      await waitFor(() => expect(sent.at(-1)).toEqual({ t: 'input', event: { k: 'release' } }))
      const buttons = sent.flatMap(message => (message.t === 'input' && message.event.k === 'button' ? [message.event.down] : []))
      expect(buttons).toEqual([true, false])
    })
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
      fireEvent(button(name), Object.assign(new MouseEvent('click', { bubbles: true, cancelable: true }), { pointerType }))
    press('Full screen', 'mouse')
    const bar = screen.getByLabelText('Controls')
    expect(bar).toHaveAttribute('inert')
    expect(screen.getByText('For the controls, move the pointer to the top edge or press Ctrl+Alt+Home.')).toBeVisible()
    // It comes when the pointer is at the upper edge, and stays while a list of it is open.
    const point = (y: number) => fireEvent.pointerMove(field(), { clientX: 300, clientY: y })
    point(1)
    expect(bar).not.toHaveAttribute('inert')
    point(40)
    fireEvent.click(button(/^Screen/))
    point(300)
    expect(bar).not.toHaveAttribute('inert')
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' })
    point(301)
    expect(bar).toHaveAttribute('inert')
    point(1)
    press('Exit full screen', 'mouse')
    press('Full screen', 'touch')
    expect(screen.getByLabelText('Controls')).not.toHaveAttribute('inert')
    press('Exit full screen', 'touch')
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
    expect(screen.getByRole('tab', { name: 'Office' })).toHaveFocus()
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

  it('says that the other PC does not share its clipboard', async () => {
    show()
    await connect()
    const sentence = 'Office does not share its clipboard. You can change that in NodeDesk on the PC, under Settings.'
    expect(screen.queryByText(sentence)).toBeNull()
    await message({ t: 'share', on: false })
    expect(screen.getByText(sentence)).toBeVisible()
  })

  describe('and its helper', () => {
    const now = (state: HelperState) => message({ t: 'helper', state })
    const say = (who: HelperLine['who'], text: string) => message({ t: 'helperLine', who, text })
    const input = () => screen.getByRole('textbox', { name: 'What the helper should do' })
    const orders = () => sent.flatMap(message => (message.t === 'helper' ? [message.order] : []))

    it('has no button for it if it is older', async () => {
      const { user } = show()
      await connect()
      noButton('AI helper')
      await now('off')
      await openHelper(user)
      expect(screen.getByText('The helper is turned off on Office. Turn it on in NodeDesk there, under Settings.')).toBeVisible()
      expect(screen.queryByRole('textbox', { name: 'What the helper should do' })).toBeNull()
    })

    it('does what the person wants, and asks', async () => {
      const { user } = show()
      await connect()
      await now('ready')
      await openHelper(user)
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
      expect(lines()).toEqual(['AI helperTypes “Dear Ada”ShowStop'])
      await user.click(button('Stop'))
      expect(orders()).toEqual([{ k: 'stop' }])
      expect(field()).toHaveFocus()
      await now('paused')
      expect(lines()).toEqual(['AI helperPaused, so that you can use Office yourself.ShowStop'])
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
      await openHelper(user)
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
    const welcome = (door = true) => message({ t: 'welcome', displays, display: 1, files: true, door })
    const offer: ToViewer = { t: 'files', offer: 7, files: [{ name: 'report.pdf', size: 2_000_000 }] }
    const hint = 'You can drop files here to send them.'
    const hold = (what: 'enter' | 'drop' | 'leave') => act(() => emit('tauri://drag-' + what, { paths: ['C:\\a.txt'], position: { x: 1, y: 1 } }))
    /** Without the hint, which is only there the first time. */
    const knows = () => { native.answers.files_hint = () => false }

    it('has no button for them if it is older', async () => {
      show()
      await connect()
      noButton('Send files')
      await welcome()
      expect(button('Send files')).toBeVisible()
    })

    it('gets files and folders that need no open screen', async () => {
      knows()
      const { user } = show()
      await connect()
      await welcome()
      await user.click(button('Send files'))
      const question = within(screen.getByRole('dialog', { name: 'Send to Office' }))
      expect(question.getByText('To get a file from Office, copy it there. NodeDesk then offers to save it here.')).toBeVisible()
      await user.click(question.getByRole('button', { name: 'Choose a folder' }))
      await user.click(button('Send files'))
      await user.click(button('Choose files'))
      expect(asked('files_pick')).toEqual([{ to: 'office', folder: true }, { to: 'office', folder: false }])
      await user.click(button('Send files'))
      // Files that are held over the window need no question any more.
      await hold('enter')
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(screen.getByText('Let go to send the files to Office.')).toBeVisible()
      await hold('drop')
      expect(asked('files_send')).toEqual([{ to: 'office', paths: ['C:\\a.txt'] }])
      expect(screen.queryByText(/^Let go/)).toBeNull()
      expect(asked('computer_give')).toEqual([])
      expect(asked('computer_pick')).toEqual([])
    })

    it('gets what is marked on the other PC, or says why not', async () => {
      knows()
      const { user } = show()
      await connect()
      await welcome()
      noButton('Get files')
      await message({ t: 'welcome', displays, display: 1, files: true, door: true, marked: true })
      native.answers.folders_marked = () => {}
      await user.click(button('Get files'))
      expect(asked('folders_marked')).toEqual([{ device: 'office' }])
      expect(lines()).toEqual([])
      native.answers.folders_marked = () => { throw 'No file is marked on Office.' }
      await user.click(button('Get files'))
      await waitFor(() => expect(lines()).toEqual(['No file is marked on Office.']))
    })

    it('says what went wrong until somebody has read it', async () => {
      knows()
      native.answers.files_pick = () => { throw 'These are too many files at once.' }
      const { user } = show()
      await connect()
      await welcome()
      await user.click(button('Send files'))
      await user.click(button('Choose files'))
      await waitFor(() => expect(lines()).toEqual(['These are too many files at once.']))
      await user.click(button('Dismiss'))
      expect(lines()).toEqual([])
    })

    it.each([
      ['has no door for them', () => welcome(false)],
      ['did not know them just now', async () => { await welcome(); await act(() => native.deliver({ older: ['office'] })) }],
    ])('gets them through its screen if it is older and %s', async (_, begin) => {
      const { user } = show()
      await connect()
      await begin()
      native.answers.computer_pick = () => { throw 'Only the first 500 files.' }
      await user.click(button('Send files'))
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(await screen.findByText('Only the first 500 files.')).toBeVisible()
      await hold('enter')
      expect(screen.getByText('Let go to send the files to Office.')).toBeVisible()
      await hold('drop')
      expect(asked('computer_give')).toEqual([{ tab: 1, paths: ['C:\\a.txt'] }])
      expect(asked('files_send')).toEqual([])
      expect(screen.queryByText('Only the first 500 files.')).toBeNull()
      await files()
      expect(screen.getByText('Sending a.txt…')).toBeVisible()
      expect(screen.getByRole('progressbar')).toHaveAttribute('value', '0.25')
      await user.click(button('Cancel'))
      expect(asked('computer_stop')).toEqual([{ tab: 1, job: 'send' }])
      expect(field()).toHaveFocus()
      await files({ state: 'failed', why: 'cancelled' } as Partial<Files>)
      expect(screen.queryByText(/a\.txt/)).toBeNull()
    })

    it('does nothing with files that are held while there is no connection', async () => {
      show()
      await connect()
      await welcome()
      await hold('enter')
      await link({ state: 'reconnecting' })
      expect(screen.queryByText(/^Let go/)).toBeNull()
      await hold('drop')
      expect([...asked('files_send'), ...asked('computer_give')]).toEqual([])
    })

    it('closes its question when the connection breaks, and gets no keys then', async () => {
      const { user } = show()
      await connect()
      await welcome()
      await user.click(button('Send files'))
      await link({ state: 'reconnecting' })
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(field()).not.toHaveFocus()
      await link({ state: 'connected' })
      expect(screen.queryByRole('dialog')).toBeNull()
      expect(field()).toHaveFocus()
    })

    it('shows what is on its way to and from any device, and leaves it alone when somebody leaves', async () => {
      knows()
      const { user, unmount } = show()
      await connect()
      await welcome()
      const lake = job({ id: 'lake', out: false, with: { id: 'phone', name: 'My phone' }, name: 'Lake.mp4', files: 1, left: null })
      await act(() => native.deliver({ jobs: [job(), lake] }))
      expect(lines()).toEqual(['3 of 12 files to Office PC, 2 minutes left700 MB of 2 GBCancel', 'Lake.mp4 from My phone700 MB of 2 GBCancel'])
      expect(screen.getAllByRole('progressbar')[0]).toHaveAttribute('value', '0.35')
      await user.click(button('Cancel Lake.mp4 from My phone'))
      expect(asked('files_cancel')).toEqual([{ id: 'lake' }])
      expect(field()).toHaveFocus()
      await act(() => native.deliver({ jobs: [], past: [past({ id: 'job', open: false })] }))
      expect(lines()).toEqual(['12 files to Office PCThey are in the Downloads folder there.'])
      await act(() => native.deliver({ jobs: [job({ id: 'more' })] }))
      unmount()
      await waitFor(() => expect(asked('computer_disconnect')).toHaveLength(1))
      expect(asked('files_cancel')).toHaveLength(1)
      expect(asked('computer_stop')).toHaveLength(0)
    })

    it('shows them also while there is no picture, but then only one line', async () => {
      show()
      await act(() => native.deliver({ jobs: [job(), job({ id: 'b' }), job({ id: 'c' })] }))
      expect(lines()).toHaveLength(1)
      expect(screen.getByText('and 2 more')).toBeVisible()
      await connect()
      expect(lines()).toHaveLength(3)
      // The picture is narrow beside the helper.
      await message({ t: 'helper', state: 'ready' })
      fireEvent.click(button('More'))
      fireEvent.click(button('AI helper'))
      expect(lines()).toHaveLength(1)
    })

    it('has its lines in one order: the offer, files, the helper and the hint', async () => {
      show()
      await connect()
      await message({ t: 'helper', state: 'working' })
      await welcome()
      await act(() => native.deliver({ jobs: [job()] }))
      await message(offer)
      await screen.findByText(hint)
      expect(lines().map(line => line?.slice(0, 10))).toEqual(['report.pdf', '3 of 12 fi', 'AI helperW', 'You can dr'])
    })

    it('gives the keyboard back to the picture when a line goes away under it', async () => {
      const { user } = show()
      await connect()
      await welcome()
      await screen.findByText(hint)
      act(() => button('Dismiss').focus())
      await user.keyboard('{Enter}')
      expect(field()).toHaveFocus()
    })

    it('says once that files can be dropped, and not before there is a picture', async () => {
      const { user, unmount } = show()
      await waitFor(() => expect(connections).toHaveLength(1))
      await link({ state: 'connecting' })
      await link({ state: 'connected' })
      await welcome()
      expect(asked('files_hint')).toHaveLength(0)
      await picture()
      expect(await screen.findByText(hint)).toBeVisible()
      await user.click(button('Dismiss'))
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
      expect(await screen.findByText(hint)).toBeVisible()
      await user.click(button('Send files'))
      await user.click(button('Choose files'))
      expect(screen.queryByText(hint)).toBeNull()
    })

    it('offers what was copied there, and nothing moves before the person wants it', async () => {
      knows()
      const { user } = show({ folder: 'Pictures' })
      await connect()
      await welcome()
      await message(offer)
      expect(lines()).toEqual(['report.pdf, 2 MBCopied on Office. Save it on this PC?Save'])
      expect(asked('computer_save')).toEqual([])
      await user.click(button('Save'))
      expect(asked('computer_save')).toEqual([{ tab: 1, offer: 7 }])
      expect(lines()).toEqual([])
      await files({ job: 'save', state: 'done', name: 'report.pdf' })
      expect(lines()).toEqual(['report.pdf is in your Pictures folder.Open folder'])
      await user.click(button('Open folder'))
      expect(asked('files_open')).toHaveLength(1)
      await user.click(button('Dismiss'))
      expect(lines()).toEqual([])
      await message({ ...offer, offer: 8, folders: true })
      expect(screen.getByText(/Folders do not work yet\. Pack them into a zip file first\.$/)).toBeVisible()
      await user.click(button('Dismiss'))
      await message({ t: 'files', offer: 9, files: [], folders: true })
      expect(lines()).toEqual(['Folders do not work yet. Pack them into a zip file first.'])
      noButton('Save')
      await user.click(button('Dismiss'))
      expect(lines()).toEqual([])
    })
  })
})
