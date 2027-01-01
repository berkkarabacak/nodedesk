import react from '@vitejs/plugin-react'
import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vitest/config'

// Vite writes folders with / on Windows too. With \ nothing below would fit, and parts would be loaded twice.
const path = (relative: string) => fileURLToPath(new URL(relative, import.meta.url)).replaceAll('\\', '/')
const desktop = path('../desktop/src')
const native = (name: string) => path(`./src/native/${name}`)
const tauri: Record<string, string> = {
  '@tauri-apps/api/core': native('tauri.ts'),
  '@tauri-apps/api/event': native('tauri.ts'),
  '@tauri-apps/api/window': native('tauri.ts'),
  '@tauri-apps/api/webview': native('tauri.ts'),
}

export default defineConfig({
  // It lies in the folder `control` of the website.
  base: './',
  plugins: [
    {
      name: 'nodedesk-browser-native',
      enforce: 'pre',
      resolveId(source, importer) {
        if (process.env.NODE_ENV === 'test' && importer?.endsWith('/native/wasm.ts')) {
          if (source.includes('nodedesk_web.js')) return native('testWasm.ts')
          if (source.includes('nodedesk_web_bg.wasm?url')) return native('testWasmUrl.ts')
        }
        if (tauri[source]) return tauri[source]
        if (importer === `${desktop}/pages/Viewer.tsx` && source === '../lib/words') return native('words.ts')
        if (importer?.startsWith(desktop) && /(^|\/)remote$/.test(source)) return native('remote.ts')
      },
      load(id) {
        if (/\/desktop\/src\/lib\/remote\.ts$/.test(id)) throw new Error('This half belongs to the installed app.')
      },
    },
    react(),
  ],
  resolve: {
    alias: { '@desktop': desktop },
    dedupe: ['react', 'react-dom', 'lucide-react'],
  },
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    // Changing the page while it runs needs a script inside it, and the rules below forbid those here too.
    hmr: false,
    fs: { allow: ['../..'] },
    proxy: process.env.NODEDESK_GOOGLE ? {
      '/pretend-google': { target: process.env.NODEDESK_GOOGLE, rewrite: address => address.replace('/pretend-google', '') },
    } : undefined,
    headers: {
      'Content-Security-Policy': "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' https://accounts.google.com/gsi/client; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self' https: wss:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
      'Cross-Origin-Opener-Policy': 'same-origin-allow-popups',
      'X-Frame-Options': 'DENY',
      'Referrer-Policy': 'no-referrer',
    },
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['src/test/setup.ts'],
    pool: 'threads',
    testTimeout: 30_000,
  },
})
