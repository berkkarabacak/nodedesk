// Opens the public website on a phone-sized and a PC-sized page and checks the
// guides and every download link. TEST_TAG is the release that the page must offer
// and that GitHub must show as Latest.
import { chromium } from 'playwright'
import assert from 'node:assert/strict'

const base = process.env.SITE ?? 'https://berkkarabacak.github.io/nodedesk/'
const release = `https://github.com/berkkarabacak/nodedesk/releases/download/${process.env.TEST_TAG}/`
const files = ['NodeDesk-Setup-x64.exe', 'NodeDesk-Android.apk', 'SHA256SUMS.txt'].map(name => release + name)
const guides = [
  ['', 'From my phone', 'Sign in on the phone'],
  ['?mode=pc', 'From another PC', 'Install NodeDesk on both PCs'],
  ['?mode=voice', 'By voice', 'Set up your headset'],
]

const browser = await chromium.launch({ channel: 'chrome' })
try {
  for (const width of [390, 1366]) {
    const page = await browser.newPage({ viewport: { width, height: 850 } })
    const errors = []
    page.on('pageerror', e => errors.push(e.message))
    for (const [query, button, step] of guides) {
      await page.goto(`${base}${query}#setup`)
      await page.getByText(step, { exact: true }).waitFor()
      assert.equal(await page.getByRole('button', { name: button }).getAttribute('aria-pressed'), 'true')
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), `${button} is too wide at ${width}`)
    }
    const links = await page.locator('a[href*="/releases/download/"]').evaluateAll(a => a.map(x => x.href))
    for (const link of links) assert(files.includes(link), `Unexpected link ${link}`)
    for (const file of files) assert(links.includes(file), `No link to ${file}`)
    if (width === 390) {
      await page.getByRole('button', { name: 'Open menu' }).click()
      await page.getByRole('link', { name: 'FAQ' }).click()
    }
    await page.getByText('Can I close the lid?', { exact: true }).click()
    await page.getByText('On many laptops, while they are plugged in').waitFor()
    assert.deepEqual(errors, [])
    await page.close()
  }
} finally {
  await browser.close()
}
console.log('The website offers', process.env.TEST_TAG)

// GitHub sends this address on to the release that is marked as Latest.
const latest = await fetch('https://github.com/berkkarabacak/nodedesk/releases/latest', {
  method: 'HEAD',
  signal: AbortSignal.timeout(20_000),
})
assert(latest.ok, `GitHub answered ${latest.status} when asked for the version marked as Latest`)
assert.equal(latest.url.split('/').pop(), process.env.TEST_TAG, 'Another version is marked as Latest, see docs/releases.md')
console.log('GitHub shows it as Latest')
