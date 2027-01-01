import { mkdirSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { fileURLToPath, URL } from 'node:url'

const crate = fileURLToPath(new URL('../../../crates/web', import.meta.url))
const output = fileURLToPath(new URL('../src/wasm', import.meta.url))
const run = (command, args) => {
  const result = spawnSync(command, args, { cwd: crate, stdio: 'inherit' })
  if (result.status !== 0) process.exit(result.status ?? 1)
}

run('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown'])
mkdirSync(output, { recursive: true })
run('wasm-bindgen', ['--target', 'web', '--out-dir', output, 'target/wasm32-unknown-unknown/release/nodedesk_web.wasm'])
