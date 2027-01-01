// Collects the licences of every library inside one of the apps into one text file.
//
//   node installer/licences.mjs windows <file>
//   node installer/licences.mjs android <file> [<list of Maven libraries, one group:name:version per line>]
//
// The setup file and the phone app contain the result. It is made from the
// locked versions, so it always matches the build. A library without a licence
// that fits GPL-3.0 stops the script.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const [app, out, maven] = process.argv.slice(2)
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const apps = {
  windows: { crates: ['apps/desktop/src-tauri', 'crates/admin', 'crates/guard', 'crates/speech'], target: 'x86_64-pc-windows-msvc', npm: 'apps/desktop' },
  android: { crates: ['apps/android/core'], target: 'aarch64-linux-android' },
}
if (!apps[app] || !out) throw new Error('Usage: node installer/licences.mjs windows|android <file>')

/** Every one of these may be combined with GPL-3.0-only. */
const fits = new Set([
  'MIT', 'MIT-0', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-1-Clause', 'BSD-2-Clause', 'BSD-3-Clause',
  'ISC', 'Zlib', '0BSD', 'CC0-1.0', 'Unlicense', 'BSL-1.0', 'MPL-2.0', 'Unicode-3.0', 'Unicode-DFS-2016',
  'CDLA-Permissive-2.0', 'OpenSSL', 'NCSA', 'GPL-3.0-only', 'GPL-3.0-or-later', 'LGPL-3.0-only', 'LGPL-3.0-or-later',
])

/** True if the SPDX expression can be satisfied with the licences above. */
function allowed(expression) {
  const words = expression.replace(/\//g, ' OR ').match(/\(|\)|[^\s()]+/g) ?? []
  let at = 0
  const one = () => {
    if (words[at] === '(') { at++; const v = any(); at++; return v }
    let name = words[at++]
    if (words[at] === 'WITH') { name += ` WITH ${words[at + 1]}`; at += 2 }
    return fits.has(name)
  }
  const all = () => { let v = one(); while (words[at] === 'AND') { at++; v = one() && v } return v }
  const any = () => { let v = all(); while (words[at] === 'OR') { at++; v = all() || v } return v }
  return words.length > 0 && any() && at === words.length
}

const wanted = /^(licen[cs]e|copying|notice|copyright|unlicense)/i
function texts(folder) {
  if (!existsSync(folder)) return []
  const found = []
  for (const name of readdirSync(folder)) {
    const path = join(folder, name)
    if (!wanted.test(name)) continue
    if (statSync(path).isDirectory()) found.push(...texts(path))
    else if (!/\.(rs|js|json|toml|spdx)$/i.test(name)) found.push(readFileSync(path, 'utf8'))
  }
  return found
}

function rust(crate, target) {
  const data = JSON.parse(execFileSync('cargo', [
    'metadata', '--format-version', '1', '--locked', '--filter-platform', target,
    '--manifest-path', join(root, crate, 'Cargo.toml'),
  ], { encoding: 'utf8', maxBuffer: 1 << 28 }))
  const packages = new Map(data.packages.map(p => [p.id, p]))
  const nodes = new Map(data.resolve.nodes.map(n => [n.id, n]))
  // Only what ends up in the program: neither build tools, nor tests, nor
  // libraries that run while compiling.
  const seen = new Set([data.resolve.root])
  for (const id of seen)
    for (const dep of nodes.get(id).deps)
      if (dep.dep_kinds.some(k => k.kind === null) && !packages.get(dep.pkg).targets.every(t => t.kind.includes('proc-macro')))
        seen.add(dep.pkg)
  return [...seen].map(id => packages.get(id)).filter(p => p.source || !p.name.startsWith('nodedesk')).map(p => ({
    name: p.name, version: p.version, licence: p.license ?? '', home: p.repository ?? p.homepage ?? '',
    people: p.authors.join(', '), texts: texts(dirname(p.manifest_path)),
  }))
}

function npm(folder) {
  const lock = JSON.parse(readFileSync(join(root, folder, 'package-lock.json'), 'utf8'))
  return Object.entries(lock.packages).filter(([path, p]) => path && !p.dev && !p.optional && !p.link).map(([path, p]) => {
    const where = join(root, folder, path)
    const info = JSON.parse(readFileSync(join(where, 'package.json'), 'utf8'))
    const home = typeof info.repository === 'string' ? info.repository : info.repository?.url ?? info.homepage ?? ''
    const author = typeof info.author === 'string' ? info.author : info.author?.name ?? ''
    return { name: info.name, version: p.version, licence: info.license ?? '', home: home.replace(/^git\+/, ''), people: author, texts: texts(where) }
  })
}

/** All Kotlin and Android libraries used here come under this one licence. */
function kotlin(list) {
  return readFileSync(list, 'utf8').split(/\s+/).filter(Boolean).map(line => {
    const [group, name, version] = line.split(':')
    if (!/^(androidx\.|org\.jetbrains(\.|$)|com\.google\.(guava|android\.material))/.test(group + '.'))
      throw new Error(`Check the licence of ${line} and add it to installer/licences.mjs`)
    return { name: `${group}:${name}`, version, licence: 'Apache-2.0', home: '', people: '', texts: [] }
  })
}

// Several programs can contain the same library.
const crates = new Map(apps[app].crates.flatMap(crate => rust(crate, apps[app].target)).map(l => [`${l.name} ${l.version}`, l]))
const libraries = [
  ...crates.values(),
  ...(apps[app].npm ? npm(apps[app].npm) : []),
  ...(maven ? kotlin(maven) : []),
].sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))

const wrong = libraries.filter(l => !allowed(l.licence))
if (wrong.length) throw new Error('These licences need a decision:\n' + wrong.map(l => `${l.name} ${l.version}: ${l.licence || 'none given'}`).join('\n'))

// Many libraries carry the same text. Print each text once.
const groups = new Map()
for (const library of libraries)
  for (const text of library.texts) {
    const tidy = text.replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim()
    if (!tidy) continue
    const key = tidy.replace(/\s+/g, ' ')
    if (!groups.has(key)) groups.set(key, { text: tidy, users: new Set() })
    groups.get(key).users.add(`${library.name} ${library.version}`)
  }

const line = '-'.repeat(72)
const parts = [
  'NodeDesk is free software under the GNU General Public License, version 3.',
  'It contains the libraries below. Thank you to everyone who wrote them.',
  '',
  ...libraries.map(l => [
    `${l.name} ${l.version}`, l.licence, l.home, l.texts.length ? '' : l.people && `by ${l.people}`,
  ].filter(Boolean).join('  |  ')),
]
for (const { text, users } of groups.values()) parts.push('', line, `For ${[...users].join(', ')}:`, '', text)
if (libraries.some(l => !l.texts.length && /Apache-2\.0/.test(l.licence)) && ![...groups.keys()].some(k => k.includes('TERMS AND CONDITIONS FOR USE, REPRODUCTION')))
  throw new Error('The text of the Apache License is missing')
writeFileSync(out, parts.join('\n') + '\n')
const bare = libraries.filter(l => !l.texts.length)
console.log(`${libraries.length} libraries, ${groups.size} texts, ${bare.length} without a text of their own`)
if (process.env.VERBOSE) console.log(bare.map(l => `${l.name} ${l.version}: ${l.licence}`).join('\n'))
