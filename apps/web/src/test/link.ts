import { vi } from 'vitest'
import type { WebLink } from '../native/link'
import type { Environment } from '../native/remote'

export class FakeLink implements WebLink {
  open = vi.fn(() => Promise.resolve())
  id = vi.fn(() => 'a'.repeat(64))
  connect = vi.fn()
  send = vi.fn()
  dated = vi.fn((json: string) => json)
  shown = vi.fn()
  close = vi.fn()
  free = vi.fn()
  message: (json: string) => void = () => {}
  media: (bytes: Uint8Array) => void = () => {}
  state: (json: string) => void = () => {}
  listen(message: (json: string) => void, media: (bytes: Uint8Array) => void, state: (json: string) => void) {
    this.message = message
    this.media = media
    this.state = state
  }
}

export function fakeEnvironment(link: FakeLink, enter = vi.fn(() => Promise.resolve(() => Promise.resolve()))): Environment {
  return { make: () => Promise.resolve(link), until: () => 123_456, enter }
}
