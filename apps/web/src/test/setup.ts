import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach, vi } from 'vitest'
import { transferSpeeds } from '@desktop/lib/speed'
import { endConnections } from '../native/remote'

HTMLDialogElement.prototype.showModal = function () { this.open = true }
HTMLDialogElement.prototype.close = function () { this.open = false }
HTMLElement.prototype.setPointerCapture = () => {}
HTMLCanvasElement.prototype.getContext = () => null
vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })

afterEach(() => {
  cleanup()
  endConnections()
  transferSpeeds.forget()
  vi.useRealTimers()
  vi.restoreAllMocks()
  localStorage.clear()
  sessionStorage.clear()
})
