import '@testing-library/jest-dom/vitest'
import { cleanup, configure } from '@testing-library/react'
import { afterEach, vi } from 'vitest'
import { transferSpeeds } from '../lib/speed'

// A busy PC needs more than the usual second, above all for the first page of a file.
configure({ asyncUtilTimeout: 10_000 })

// What the browser of the tests cannot do.
HTMLDialogElement.prototype.showModal = function () { this.open = true }
HTMLDialogElement.prototype.close = function () { this.open = false }
HTMLElement.prototype.setPointerCapture = () => {}
HTMLCanvasElement.prototype.getContext = () => null
vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })

// Each test renders into a fresh DOM and starts the app anew.
afterEach(() => {
  cleanup()
  transferSpeeds.forget()
  sessionStorage.clear()
  vi.useRealTimers()
})
