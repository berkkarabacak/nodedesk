// Run against a built desktop frontend, the published directory, and the test relay.
// Use two fresh browser contexts. The only media source here is a colored canvas.
import { chromium } from 'playwright'
import { resolve } from 'node:path'
import assert from 'node:assert/strict'

const browser = await chromium.launch({ channel: 'chrome' })
const origin = 'http://tauri.localhost'
async function open(jpeg) {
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
  await page.addInitScript(fallback => {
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
      const paint = () => {
        g.fillStyle = window.color
        g.fillRect(0,0,480,270)
        if (window.source.active) requestAnimationFrame(paint)
      }
      paint()
      return window.source
    }
  }, jpeg)
  await page.goto(origin)
  await page.getByRole('button',{name:/Internet support/}).click()
  await page.getByRole('button',{name:'Create one-time code'}).waitFor()
  return page
}
try {
  for (const jpeg of [false,true]) {
    const [host,helper] = await Promise.all([open(jpeg),open(jpeg)])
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
    console.log('Default relay and matching verification confirmed. No capture before consent.')
    await host.getByRole('checkbox').check()
    await btn(host,'Share view only').click()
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
    await btn(host,'Stop sharing').click()
    await helper.getByRole('button',{name:'Create one-time code'}).waitFor()
    assert.equal(await host.evaluate(()=>window.source.active),false)
    assert.equal(await helper.locator('canvas').isVisible(),false)
    console.log('Disconnect ended capture and closed the viewer')
    await Promise.all([host.close(),helper.close()])
  }
} finally { await browser.close() }
