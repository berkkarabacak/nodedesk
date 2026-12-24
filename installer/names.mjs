// Checks the first rule of docs/one-app.md: people read the names NodeDesk,
// Windows, Android and Google, and no other product's.
//
//   node installer/names.mjs
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const files = execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard', '--deduplicate'], { cwd: root, encoding: 'utf8' })
  .split('\n').filter(Boolean)

/** Remote desktop, streaming and network products. Nothing in the apps may even mention them. */
const never = /sunshine|moonlight|tailscale|wireguard|zerotier|vb-?(cable|audio)|virtual[- ]display[- ]driver|teamviewer|anydesk|rustdesk|parsec\b/i
/** Libraries. Code has to name them, sentences must not. */
const quiet = /\b(iroh|n0|vosk|kaldi|tauri|webview2?|quic|rustls|ffmpeg|openh264|compose|react|gradle|sqlite)\b/i

/** Licences, the history of decisions, and the old server that only version 1 uses. */
const exempt = [
  /^THIRD_PARTY_NOTICES\.md$/, /^LICENSE/, /^docs\/adr\//, /^docs\/upstream\.md$/, /^services\/relay\//, /^deploy\/relay\//,
  /^\.github\/workflows\/relay/, /^installer\/(names|licences)\.mjs$/, /^installer\/windows\/(SOURCES|Voice-Apache-2\.0)\.txt$/,
  /(^|\/)(package-lock\.json|Cargo\.lock)$/, /\.(png|svg|ico|icns|jar|webp|h264|wav|bin)$/,
]
const shown = /\.(rs|ts|tsx|kt|cs|xml|html|nsi|nsh)$/
const tests = /(^|\/)(tests?|examples|androidTest)\/|\.test\.tsx?$/

/** Everything in a source file that could be a sentence: quoted text with a space in it, and the text between tags. */
function sentences(line, path) {
  const code = line.replace(/(^|\s)\/\/.*$/, '').replace(/^\s*\*.*$/, '')
  const found = [...code.matchAll(/(["'`])((?:\\.|(?!\1).)*)\1/g)].map(m => m[2]).filter(text => /[a-z]\s+[a-z]/i.test(text))
  if (/\.(tsx|xml|html)$/.test(path)) found.push(...[...code.matchAll(/>([^<>{}]*[a-z][^<>{}]*)</gi)].map(m => m[1]))
  return found
}

let bad = 0
const complain = (path, line, text) => { bad++; console.log(`${path}:${line}: ${text.trim().slice(0, 140)}`) }
for (const path of files) {
  if (exempt.some(e => e.test(path))) continue
  let text
  try { text = readFileSync(resolve(root, path), 'utf8') } catch { continue } // deleted, not committed yet
  text.split('\n').forEach((line, i) => {
    if (line.includes('names-ok')) return // with a reason next to it
    if (never.test(line)) complain(path, i + 1, line)
    else if (shown.test(path) && !tests.test(path))
      for (const sentence of sentences(line, path)) if (quiet.test(sentence)) complain(path, i + 1, sentence)
  })
}
if (bad) {
  console.log(`\n${bad} places name another product. See the rules in docs/one-app.md.`)
  process.exit(1)
}
console.log(`${files.length} files, no other product is named.`)
