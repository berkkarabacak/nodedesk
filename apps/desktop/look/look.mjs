// Opens the pages of the app in a hidden browser, with a pretended PC and in windows of many sizes, and looks for text
// that is cut off, too small or hard to read, for buttons without a name, for lists without room, and for errors of
// the page. Then it goes through each page with the Tab key alone and reads it the way a screen reader does.
//
//   npm run look                      everything
//   npm run look -- settings          only pages with this in their name, or "^(tabs|own)"
//   npm run look -- "" C:/pictures    also saves a picture of each

import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createServer } from 'vite'
import { probe } from './probe.mjs'
import { walk } from './walk.mjs'

const EDGE = process.env.EDGE ?? 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
const [only = '', pictures] = process.argv.slice(2)
const wait = ms => new Promise(done => setTimeout(done, ms))

const small = [720, 520]
const usual = [1100, 760]
const wide = [1600, 1000]
/** The smallest window at 200 percent, and the usual one. */
const large = [360, 260, 2]
const larger = [550, 380, 2]
const all = [small, usual, wide, large, larger]

const settings = 'pc=lid&press=Settings'
const open = '&press=Using another PCAutomatic picture, sound on, touch&press=About NodeDeskVersion 2.0.0'
/** The window of another PC. `then` is what gets pressed there. */
const other = (more = '', then = '') => `pc=two&press=Connect to Office PC${more}${then && `&press=${then}`}`

/** Three PCs are open. `then` is what gets pressed after that. */
const tabs = (...then) => ['Connect to Office PC', 'Home', 'Other devices3', 'Connect to Living room', 'Home', 'Connect to Travel laptop', ...then]
  .map(name => `press=${name}`).join('&') + '&other=single'

/** Name, what the page is asked for, and sizes. What there is to ask for stands in src/dev/pretend.ts. */
const pages = [
  ['home', '', all],
  // The widths where the page changes its shape.
  ['home-widths', 'pc=online', [[320, 700], [390, 844], [599, 700], [600, 700], [739, 700], [740, 700], [1024, 768], [1536, 1024], [1920, 1080]]],
  ['home-others', 'pc=online&press=Other devices3', all],
  ['home-search', 'pc=online&press=Find a device', [small, usual, larger]],
  ['home-add', 'press=Add a computer', all],
  ['home-account', 'pc=long&press=Your account', [small, usual, large]],
  ['home-menu', 'press=More for Office PC', [small, usual, larger]],
  ['home-nobody-there', 'pc=away', [small, usual, larger]],
  ['home-long', 'pc=long', all],
  ['home-many', 'pc=many&files=several', all],
  ['home-remembered', 'pc=remembered', [small]],
  ['home-connected', 'pc=speaking&files=many', [small, usual, larger]],
  ['home-both', 'pc=both', [small, large, larger]],
  ['home-crowd', 'pc=crowd&press=Disconnect', [small, usual, larger]],
  ['home-lid', 'pc=lid&update=ready', [small, larger]],
  ['home-offline', 'pc=offline', [small]],
  ['home-off', 'pc=off', [small]],
  ['first-start', 'pc=out', all],
  ['first-start-problem', 'pc=noInternet', [small, larger]],
  ['no-other-devices', 'pc=alone', all],
  ['files-failed', 'files=failed-full', [small, larger]],
  ['files-held', 'held=Office PC', [small]],
  ['files-huge', 'files=huge', [small, larger]],
  ['files-paused', 'files=paused', [small]],
  ['files-far', 'files=far', [small, larger]],
  ['files-reading', 'files=reading', [small]],
  ['folders', 'press=Folders of Office PC', all],
  ['folders-chosen', 'pc=long&files=sending&press=Folders of DESKTOP-NEXT-TO-THE-WINDOW-ON-THE-SECOND-FLOOR-BEHIND-THE-PLANT-FROM-GRANDMA&press=Documents on this PC&press=Letters on this PC&press=Budget.xlsx on this PC', all],
  ['folders-failed', 'press=Folders of Office PC&fails=folders_list', [small, larger]],
  ['quit', 'files=sending&then=quit', [small, larger]],
  ['settings', settings + open, all],
  ['settings-out', 'pc=out&press=Settings', [small, larger]],
  ['visits', `${settings}&press=Past connectionsWhich of your devices used this PC, and when.`, [small, larger]],
  ['licences', `${settings}&press=About NodeDeskVersion 2.0.0&press=Licences`, [small]],
  ['pc', other(), [small, [1008, 700], [1280, 768], larger]],
  ['pc-long', other().replace('pc=two', 'pc=two&files=several&other=offer'), [small, [1280, 768], larger]],
  ['pc-more', other('', 'More'), [small, [1280, 768], larger]],
  ['pc-sound', other('', 'Sound, microphone on'), [small, [1008, 700], [1280, 768]]],
  ['pc-sound-narrow', other('', 'Sound, microphone on'), [large, larger]],
  ['pc-sound-older', other('&other=older', 'Sound'), [[1280, 768]]],
  ['pc-sound-deaf', other('&other=deaf', 'Sound'), [[1280, 768]]],
  ['pc-clipboard', other('', 'Clipboard'), [small, [1280, 768], wide]],
  ['pc-clipboard-files', other('&other=copied', 'Clipboard'), [small, [1280, 768]]],
  ['pc-clipboard-picture', other('&other=picture', 'Clipboard'), [small, [1280, 768]]],
  ['pc-clipboard-nothing', other('&other=nothing', 'Clipboard'), [[1280, 768]]],
  ['pc-clipboard-narrow', other('&other=kept', 'More&press=Clipboard'), [large, larger]],
  ['pc-slow', other('&other=slow'), [small, [1280, 768], larger]],
  ['pc-way', other('&other=slow', 'More'), [small, [1280, 768], larger]],
  ['pc-large', other('', 'More&press=200 %'), [[1280, 768]]],
  ['pc-helper', other('&other=helper-works', 'More&press=AI helper'), [[1280, 768]]],
  ['pc-locked', other('&other=locked'), [small, larger]],
  ['pc-lost', other('&other=lost'), [small, larger]],
  ['pc-waking', other('&other=waking'), [small, larger]],
  ['pc-asleep', other('&other=asleep'), [small]],
  ['tabs', tabs(), [small, usual, wide, large, larger]],
  ['tabs-plus', other('', 'Open another PC').replace('pc=two', 'pc=online'), [small, [1280, 768], larger]],
  ['tabs-plus-nobody', other('', 'Open another PC'), [[1280, 768], large]],
  ['tabs-start', tabs('Home'), [small, usual, larger]],
  ['tabs-menu', 'pc=two&other=single&press=Connect to Office PC&menu=Office PC', [small, [1280, 768]]],
  ['own', 'pc=two&own=Office PC&other=single', [small, [1280, 768], larger]],
  ['settings-shortcuts', 'pc=two&press=Settings&press=This PC&press=Files&press=ShortcutsGo from one PC to another with a few keys', [small, [1280, 768], larger]],
  ['tabs-settings', tabs('Home', 'Settings'), [small]],
]

const server = await createServer({ root: join(dirname(fileURLToPath(import.meta.url)), '..'), logLevel: 'error', server: { port: 14700, strictPort: false } })
await server.listen()
const profile = mkdtempSync(join(tmpdir(), 'nodedesk-look-'))
const edge = spawn(EDGE, [
  '--headless=new', '--disable-gpu', '--mute-audio', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-sync',
  '--disable-background-networking', '--disable-component-update', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank',
], { stdio: 'ignore' })
let bad = 0
let socket
try {
  const where = join(profile, 'DevToolsActivePort')
  for (let n = 0; n < 240 && !(existsSync(where) && readFileSync(where, 'utf8').includes('\n')); n++) await wait(250)
  const [port] = readFileSync(where, 'utf8').split('\n')
  const tab = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(({ type }) => type === 'page')
  socket = new WebSocket(tab.webSocketDebuggerUrl)
  await new Promise((done, failed) => Object.assign(socket, { onopen: done, onerror: failed }))
  const waiting = new Map()
  let errors = []
  socket.onmessage = ({ data }) => {
    const { id, method, result, params } = JSON.parse(data)
    if (id) waiting.get(id)?.(result)
    else if (method === 'Runtime.exceptionThrown') errors.push(`ERROR ${params.exceptionDetails.exception?.description}`)
    else if (method === 'Runtime.consoleAPICalled' && ['warning', 'error'].includes(params.type)) errors.push(params.args.map(({ value, description }) => value ?? description).join(' '))
  }
  let last = 0
  const send = (method, params = {}) => new Promise(done => {
    waiting.set(++last, done)
    socket.send(JSON.stringify({ id: last, method, params }))
  })
  const ask = async expression => {
    const answer = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })
    if (answer?.exceptionDetails) throw new Error(`${expression.slice(0, 80)}: ${answer.exceptionDetails.exception?.description}`)
    return answer?.result?.value
  }
  /** The page stands still when nothing in it has changed for a moment. Progress bars and pictures do not count. */
  const settled = async () => {
    let [before, still] = ['', 0]
    for (const end = Date.now() + 20_000; Date.now() < end && still < 4; await wait(200)) {
      const now = await ask('window.used && document.body.innerText.trim() + document.querySelectorAll("*").length')
      still = now && now === before ? still + 1 : 0
      before = now
    }
    return still >= 4
  }

  await Promise.all([send('Page.enable'), send('Runtime.enable'), send('Accessibility.enable'), send('Emulation.setFocusEmulationEnabled', { enabled: true })])
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] })
  if (pictures) mkdirSync(pictures, { recursive: true })
  for (const [name, asked, sizes] of pages) {
    if (!new RegExp(only).test(name)) continue
    for (const [width, height, scale = 1] of sizes) {
      errors = []
      await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false })
      await send('Page.navigate', { url: `http://localhost:${server.config.server.port}/?${encodeURI(asked)}` })
      const still = await settled()
      const problems = still ? JSON.parse(await ask(`(${probe})()`)) : ['NEVER STANDS STILL']
      if (pictures) writeFileSync(join(pictures, `${name}-${width}x${height}.png`), (await send('Page.captureScreenshot', { format: 'png' })).data, 'base64')
      if (still) problems.push(...await walk(send, ask))
      problems.push(...errors)
      bad += problems.length
      const size = `${width}x${height}${scale > 1 ? ` at ${scale * 100} percent` : ''}`
      console.log(`${name} ${size}: ${problems.length ? '\n  ' + problems.join('\n  ') : 'good'}`)
    }
  }
} finally {
  // Whoever only stops the first process leaves the others of the browser behind.
  const over = new Promise(done => edge.once('exit', done))
  if (socket) socket.send(JSON.stringify({ id: 0, method: 'Browser.close' }))
  else edge.kill()
  await Promise.race([over, wait(10_000)])
  await server.close()
  for (let n = 0; n < 20 && existsSync(profile); n++) {
    try { rmSync(profile, { recursive: true, force: true }) } catch { await wait(500) }
  }
}
console.log(bad ? `${bad} to look at.` : 'All good.')
process.exit(bad ? 1 : 0)
