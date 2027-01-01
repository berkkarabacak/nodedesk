import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@desktop/index.css'
import './index.css'
import App from './App'
import { topLevel } from './safety'

if (!topLevel(window)) {
  document.body.textContent = 'Open NodeDesk in its own tab.'
  throw new Error('NodeDesk does not run inside a frame.')
} else {
  createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>)
}
