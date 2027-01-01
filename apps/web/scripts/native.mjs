// Builds the part of the page that connects to a PC. Needs the target wasm32-unknown-unknown, wasm-bindgen of the
// version in crates/web/Cargo.lock, and a clang that knows wasm32, for example the one of the Android NDK.
import { existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, URL } from 'node:url'

const root = fileURLToPath(new URL('../../..', import.meta.url))
const crate = join(root, 'crates', 'web')
const output = process.env.NODEDESK_WEB_OUT ?? fileURLToPath(new URL('../src/wasm', import.meta.url))
const kind = process.env.NODEDESK_WEB_KIND ?? 'web'
const env = { ...process.env }
const run = (command, args, more = {}) => {
  const result = spawnSync(command, args, { cwd: crate, stdio: 'inherit', env, ...more })
  if (result.error) console.error(`${command}: ${result.error.message}`)
  if (result.status !== 0) process.exit(result.status ?? 1)
  return result
}

const ndk = process.env.ANDROID_HOME && join(process.env.ANDROID_HOME, 'ndk')
if (!env.CC_wasm32_unknown_unknown && ndk && existsSync(ndk)) {
  const end = process.platform === 'win32' ? '.exe' : ''
  for (const version of readdirSync(ndk)) {
    const tools = join(ndk, version, 'toolchains', 'llvm', 'prebuilt')
    const machine = existsSync(tools) && readdirSync(tools)[0]
    if (!machine) continue
    env.CC_wasm32_unknown_unknown = join(tools, machine, 'bin', `clang${end}`)
    env.AR_wasm32_unknown_unknown = join(tools, machine, 'bin', `llvm-ar${end}`)
  }
}

// The names of folders on this PC do not belong into a public file.
const cargo = process.env.CARGO_HOME ?? join(homedir(), '.cargo')
env.CARGO_ENCODED_RUSTFLAGS = [`--remap-path-prefix=${cargo}=cargo`, `--remap-path-prefix=${root.replace(/[\\/]$/, '')}=nodedesk`]
  .join('\x1f')
env.CARGO_TARGET_DIR = join(crate, 'target')

const bindgen = process.env.WASM_BINDGEN ?? 'wasm-bindgen'
const wanted = /name = "wasm-bindgen"\r?\nversion = "([^"]+)"/.exec(readFileSync(join(crate, 'Cargo.lock'), 'utf8'))[1]
const found = spawnSync(bindgen, ['--version'], { encoding: 'utf8' }).stdout?.trim()
if (found !== `wasm-bindgen ${wanted}`) {
  console.error(`wasm-bindgen ${wanted} is needed, found: ${found || 'none'}`)
  process.exit(1)
}

run('cargo', ['build', '--release', '--locked', '--target', 'wasm32-unknown-unknown'])
mkdirSync(output, { recursive: true })
run(bindgen, [
  '--target', kind, '--remove-name-section', '--remove-producers-section', '--out-dir', output,
  join(crate, 'target', 'wasm32-unknown-unknown', 'release', 'nodedesk_web.wasm'),
])
const made = readFileSync(join(output, 'nodedesk_web_bg.wasm'))
for (const private_ of [homedir(), homedir().replaceAll('\\', '/')]) {
  if (made.includes(private_)) {
    console.error('The file names a folder of this PC.')
    process.exit(1)
  }
}
console.log(`${Math.round(made.length / 1024)} KB`)
