import { afterEach, expect, it, vi } from 'vitest'
import { shared } from './handover'
import { pcIn } from './remote'
import { pretend, usual } from '../dev/pretend'

afterEach(() => vi.unstubAllGlobals())

function browser() {
  let tell: (event: unknown) => void = () => {}
  const listen = vi.fn((_: string, listener: typeof tell) => { tell = listener })
  const releaseBuffer = vi.fn()
  vi.stubGlobal('chrome', { webview: { addEventListener: listen, releaseBuffer } })
  return { listen, releaseBuffer, post: (media: number | undefined, record: ArrayBuffer) => tell({ additionalData: { media }, getBuffer: () => record }) }
}

it('gives every record to the connection it is for, and gives the memory back', () => {
  const { listen, releaseBuffer, post } = browser()
  const [one, two] = [vi.fn(), vi.fn()]
  const end = shared(1, one)
  shared(2, two)
  expect(listen).toHaveBeenCalledTimes(1)
  const [first, second, late, strange] = [1, 2, 3, 4].map(size => new ArrayBuffer(size))
  post(1, first)
  post(2, second)
  expect(one.mock.calls).toEqual([[first]])
  expect(two.mock.calls).toEqual([[second]])
  end()
  post(1, late)
  post(undefined, strange)
  expect(one).toHaveBeenCalledTimes(1)
  expect(releaseBuffer.mock.calls).toEqual([[first], [second], [late], [strange]])
})

it('gives the memory back also if a record makes trouble', () => {
  const { releaseBuffer, post } = browser()
  shared(3, () => { throw new Error('damaged') })
  expect(() => post(3, new ArrayBuffer(1))).toThrow('damaged')
  expect(releaseBuffer).toHaveBeenCalledTimes(1)
})

it('leaves everything to the channel where nothing can be shared', () => {
  expect(() => shared(4, () => {})()).not.toThrow()
  vi.stubGlobal('chrome', { webview: {} })
  expect(() => shared(5, () => {})()).not.toThrow()
})

it('sends clicks without waiting for an answer, but never before the connection', async () => {
  const pc = pretend(usual, () => ({ take() {}, shown() {}, stop() {} }))
  const postMessage = vi.fn()
  vi.stubGlobal('chrome', { webview: { postMessage } })
  vi.stubGlobal('location', { hostname: 'tauri.localhost' })
  const other = pcIn(7)
  const names = () => pc.calls.map(([name]) => name).filter(name => name.startsWith('computer_'))
  const connected = other.connect('office', { width: 1, height: 1, fps: 60, sound: false }, () => {}, () => {})
  const early = other.send({ t: 'needKey' })
  expect(postMessage).not.toHaveBeenCalled()
  await Promise.all([connected, early])
  expect(names()).toEqual(['computer_connect', 'computer_send'])
  await other.send({ t: 'needKey' })
  await other.shown(5)
  const said = postMessage.mock.calls.map(([text]) => JSON.parse(text as string) as object)
  // Without the first five, and without the right key in the fifth, Tauri would answer each of them.
  const pass = { cmd: '', callback: 0, error: 0, payload: null, __TAURI_INVOKE_KEY__: '' }
  expect(said).toEqual([{ ...pass, tab: 7, message: { t: 'needKey' } }, { ...pass, tab: 7, shown: 5 }])
  expect(names()).toHaveLength(2)
})
