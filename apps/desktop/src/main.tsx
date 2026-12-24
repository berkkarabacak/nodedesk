import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App'

if (import.meta.env.PROD) {
  // This is the window of an app, not a page to reload or print.
  window.addEventListener('contextmenu', event => {
    if (!(event.target instanceof HTMLInputElement)) event.preventDefault()
  })
} else if (!('__TAURI_INTERNALS__' in window)) {
  await (await import('./dev/pretend')).start(location.search)
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
