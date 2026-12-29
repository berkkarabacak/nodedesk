// The short ways between this page and the native half, see handover.rs. Pictures and sound come in memory that
// both share. Where the browser part of Windows is too old for that, they come through the channel with the same
// number. Clicks and keys go as messages that nobody answers.

import type { ToHost } from './remote'

type Take = (record: ArrayBuffer) => void
type Shared = Event & { additionalData?: { media?: number }; getBuffer(): ArrayBuffer }
type Browser = {
  addEventListener(name: 'sharedbufferreceived', listener: (event: Shared) => void): void
  releaseBuffer(buffer: ArrayBuffer): void
  postMessage(message: string): void
}

const browserPart = () => (window as { chrome?: { webview?: Partial<Browser> } }).chrome?.webview

const takers = new Map<number, Take>()
let listens: Browser | undefined

/** Passes on what is shared under this number. The record is only there until `take` is done. Returns how to end it. */
export function shared(number: number, take: Take): () => void {
  const browser = browserPart() as Browser | undefined
  if (browser?.releaseBuffer && browser !== listens) {
    listens = browser
    browser.addEventListener('sharedbufferreceived', event => {
      const record = event.getBuffer()
      try {
        takers.get(event.additionalData?.media ?? -1)?.(record)
      } finally {
        // Otherwise it stays until the page has time to tidy up, and sixty pictures a second are a lot.
        browser.releaseBuffer(record)
      }
    })
  }
  takers.set(number, take)
  return () => void takers.delete(number)
}

/** Tauri hears every message first, and complains about each that does not have this form. Without its key it does nothing. */
const PASS = { cmd: '', callback: 0, error: 0, payload: null, __TAURI_INVOKE_KEY__: '' }

/** For the PC in this tab. False if there is no short way, for example while NodeDesk is being worked on. */
export function post(said: { tab: number; message: ToHost } | { tab: number; shown: number }): boolean {
  const browser = browserPart()
  if (!browser?.postMessage || location.hostname !== 'tauri.localhost') return false
  browser.postMessage(JSON.stringify({ ...PASS, ...said }))
  return true
}
