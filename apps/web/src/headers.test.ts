import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

const read = (name: string) => readFileSync(name, 'utf8')

// The website cannot send rules of its own, so they have to be in the page, before anything is loaded.
it('carries its rules for browsers itself', () => {
  const page = read('index.html')
  const rules = /http-equiv="Content-Security-Policy" content="([^"]+)"/.exec(page)![1]
  expect(rules).toContain("default-src 'self'; script-src 'self' 'wasm-unsafe-eval' https://accounts.google.com/gsi/client;")
  expect(page.indexOf('Content-Security-Policy')).toBeLessThan(page.indexOf('<script'))
  expect(page).toContain('<meta name="referrer" content="no-referrer" />')
  expect(read('vite.config.ts')).toContain(rules)
})
