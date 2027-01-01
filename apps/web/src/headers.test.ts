import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

const read = (name: string) => readFileSync(name, 'utf8')

it('has the same rules for browsers at every server', () => {
  const plain = Object.fromEntries([...read('public/_headers').matchAll(/^ {2}([\w-]+): (.+)$/gm)].map(([, key, value]) => [key, value.trim()]))
  const [{ source, headers }] = (JSON.parse(read('public/vercel.json')) as { headers: { source: string; headers: { key: string; value: string }[] }[] }).headers
  expect(source).toBe('/(.*)')
  expect(Object.fromEntries(headers.map(({ key, value }) => [key, value]))).toEqual(plain)
  expect(plain['Content-Security-Policy']).toContain("frame-ancestors 'none'")
  expect(read('vite.config.ts')).toContain(plain['Content-Security-Policy'])
})
