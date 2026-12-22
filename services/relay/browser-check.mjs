// Run against a built desktop frontend, the published directory, and the test relay.
// Use two fresh browser contexts. The only media source here is a colored canvas.
import { chromium } from 'playwright'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'

const browser = await chromium.launch({ channel: 'chrome' })
const origin = 'http://tauri.localhost'
async function open(jpeg, simulatedHost) {
  const page = await browser.newPage({ viewport: {width:860,height:720} })
  page.setDefaultTimeout(18000)
  page.on('pageerror', e => console.error(e.message))
  page.on('console', e => { if (e.type() === 'error') console.error(e.text()) })
  await page.route(origin + '/**', route => {
    const url = new URL(route.request().url())
    const name = url.pathname === '/' ? '/index.html' : url.pathname
    if (name !== '/index.html' && !/^\/assets\/[a-zA-Z0-9_-]+\.(css|js)$/.test(name)) return route.fulfill({status:404})
    return route.fulfill({path:resolve('apps/desktop/dist' + name)})
  })
  await page.addInitScript(([fallback, mock]) => {
    if (mock) {
      window.inputEvents = []
      window.revoked = false
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => 1, unregisterCallback: () => {},
        async invoke(name, args) {
          switch(name) {
            case 'get_app_info': return {onboarded:false}
            case 'get_settings': return {}
            case 'plugin:event|listen': return 1
            case 'plugin:event|unlisten': return
            case 'request_control': return 'synthetic-token'
            case 'support_input':
              if (args.token !== 'synthetic-token' || window.revoked) throw Error('Invalid lease')
              window.inputEvents.push(args.event)
              return
            case 'end_control': window.revoked = true; return
            default: throw Error('Unexpected test bridge invocation ' + name)
          }
        },
      }
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} }
    }
    if (fallback) Object.defineProperty(window, 'VideoDecoder', {value:undefined})
    window.captures = 0
    navigator.mediaDevices.getDisplayMedia = async () => {
      window.captures++
      const canvas = document.createElement('canvas')
      canvas.width = 480
      canvas.height = 270
      const g = canvas.getContext('2d')
      window.color = '#dd1100'
      window.source = canvas.captureStream(20)
      const track = window.source.getVideoTracks()[0]
      const settings = track.getSettings()
      track.getSettings = () => ({...settings,displaySurface:'monitor'})
      const paint = () => {
        g.fillStyle = window.color
        g.fillRect(0,0,480,270)
        if (window.source.active) requestAnimationFrame(paint)
      }
      paint()
      return window.source
    }
  }, [jpeg,simulatedHost])
  await page.goto(origin)
  await page.getByRole('button',{name:/Internet support/}).click()
  await page.getByRole('button',{name:'Create one-time code'}).waitFor()
  if (process.env.TEST_RELAY_OVERRIDE) {
    await page.getByText('Relay settings', { exact: true }).click()
    await page.getByLabel('Custom relay address').fill(process.env.TEST_RELAY_OVERRIDE)
  }
  return page
}
try {
  for (const [jpeg,control] of [[false,false],[true,false],[false,true]]) {
    const [host,helper] = await Promise.all([open(jpeg,control),open(jpeg,false)])
    const btn = (p,name) => p.getByRole('button',{name,exact:true})
    await btn(host,'Create one-time code').click()
    const code = await host.locator('p.font-mono').innerText()
    await helper.getByPlaceholder('XXXX XXXX XXXX XXXX').fill(code)
    await btn(helper,'Connect').click()
    const check = await helper.locator('p.font-mono').innerText()
    await host.getByRole('checkbox').waitFor()
    assert.match(check,/^\d{6}$/)
    assert.equal(check,await host.locator('p.font-mono').innerText())
    assert.equal(await host.evaluate(()=>window.captures),0)
    assert.equal(await btn(host,'Share view only').isEnabled(),false)
    console.log('Relay and matching verification confirmed. No capture before consent.')
    await host.getByRole('checkbox').check()
    await btn(host,control ? 'Allow remote control' : 'Share view only').click()
    await btn(host,'Stop sharing').waitFor()
    const pixel = async channel => helper.waitForFunction(ch => {
      const canvas = document.querySelector('canvas')
      if (canvas.width !== 480 || canvas.height !== 270) return false
      const rgb = canvas.getContext('2d').getImageData(33,22,1,1).data
      return rgb[ch] > 160 && rgb[1-ch] < 50
    },channel)
    await pixel(0)
    await host.evaluate(()=> { window.color = '#00dd11' })
    await pixel(1)
    console.log(jpeg ? 'JPEG fallback delivered both colors' : 'Default codec delivered both colors')
    if (control) {
      await helper.locator('canvas').click()
      await helper.keyboard.press('a')
      await host.waitForFunction(() => window.inputEvents.some(e => e.kind === 'pointer' && e.action === 'up') &&
        window.inputEvents.some(e => e.kind === 'key' && e.vk === 65 && !e.down))
      await btn(host,'Switch to view only').click()
      await helper.getByText('View only',{exact:true}).waitFor()
      assert.equal(await host.evaluate(()=>window.revoked), true)
      const count = await host.evaluate(()=>window.inputEvents.length)
      await helper.locator('canvas').click()
      await helper.keyboard.press('a')
      await host.evaluate(()=>{ window.color = '#dd1100' })
      await pixel(0)
      assert.equal(await host.evaluate(()=>window.inputEvents.length),count)
      console.log('Mock native bridge received approved pointer and keyboard events. Revocation prevented further inputs.')
    }
    await btn(host,'Stop sharing').click()
    await helper.getByRole('button',{name:'Create one-time code'}).waitFor()
    assert.equal(await host.evaluate(()=>window.source.active),false)
    assert.equal(await helper.locator('canvas').isVisible(),false)
    console.log('Disconnect ended capture and closed the viewer')
    await Promise.all([host.close(),helper.close()])
  }
} finally { await browser.close() }
