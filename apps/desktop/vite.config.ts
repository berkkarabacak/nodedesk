import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    // The native half expects the page here.
    port: 1420,
    strictPort: true,
    // Building the native half locks files, and watching them would stop the server.
    watch: { ignored: ['**/src-tauri/**'] },
    // The licences lie at the top of the repository.
    fs: { allow: ['../..'] },
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['src/test/setup.ts'],
    pool: 'threads',
    // A busy PC needs more than the usual five seconds.
    testTimeout: 30_000,
  },
})
