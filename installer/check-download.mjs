import { chromium } from 'playwright'
import assert from 'node:assert/strict'
const base = 'https://berkkarabacak.github.io/nodedesk/'
const download = 'https://github.com/berkkarabacak/nodedesk/releases/download/' + process.env.TEST_TAG + '/NodeDesk-Setup-x64.exe'
const browser = await chromium.launch({channel:'chrome'})
try {
  for (const width of [390,1366]) {
    const page = await browser.newPage({viewport:{width,height:850}})
    const errors = []
    page.on('pageerror',e=>errors.push(e.message))
    await page.goto(base + '?help=1#setup')
    await page.getByRole('button',{name:'I need help'}).waitFor()
    await page.getByText('Open Internet support',{exact:true}).waitFor()
    const hrefs = await page.locator('a[href$=".exe"]').evaluateAll(a=>a.map(x=>x.href))
    assert(hrefs.length >= 3 && hrefs.every(link=>link===download))
    await page.getByRole('button',{name:'I’m helping'}).click()
    await page.getByText('Enter their code',{exact:true}).waitFor()
    await page.getByRole('button',{name:'My PCs'}).click()
    await page.getByText('Pair once, then connect',{exact:true}).waitFor()
    await page.getByText('Already on a private network?').click()
    await page.getByRole('button',{name:'See private network setup'}).click()
    await page.getByRole('button',{name:'Close tour'}).click()
    assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth + 1))
    await page.goto(base)
    await page.getByText('Enable Remote Desktop',{exact:true}).waitFor()
    assert.equal(await page.getByRole('button',{name:'Windows RDP'}).getAttribute('aria-pressed'), 'true')
    await page.getByText('Choose what to share',{exact:true}).waitFor()
    const direct = await page.locator('a[href$=".exe"]').evaluateAll(a=>a.map(x=>x.href))
    assert(direct.length >= 3 && direct.every(link=>link===download))
    assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth + 1))
    await page.getByRole('button',{name:'My PCs'}).click()
    await page.getByText('Sign in on both PCs',{exact:true}).waitFor()
    const mine = await page.locator('a[href$=".exe"]').evaluateAll(a=>a.map(x=>x.href))
    assert(mine.length >= 3 && mine.every(link=>link===download))
    assert.equal(await page.getByRole('button',{name:'My PCs'}).getAttribute('aria-pressed'), 'true')
    assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth + 1))
    await page.getByText('Can I copy and paste between PCs?',{exact:true}).click()
    await page.getByText('Sync text both ways',{exact:true}).waitFor()
    await page.getByText('Can I use my microphone in a remote call?',{exact:true}).click()
    await page.getByText('Use my microphone',{exact:true}).waitFor()
    assert.equal(await page.locator('a[href*="vb-audio.com"]').count(),0)
    await page.getByRole('button',{name:'Windows RDP'}).click()
    await page.getByText('Enter the PC name',{exact:true}).waitFor()
    assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth + 1))
    assert.deepEqual(errors,[])
    console.log('RDP default, personal mode, friend guide, helper steps, Windows links, private tour and page width verified at',width)
  }
} finally { await browser.close() }
